package com.gitpushstudio

import java.io.File
import java.io.InputStream
import java.util.zip.ZipInputStream

object Scanner {
    const val LARGE = 100L * 1024 * 1024
    private const val SCAN_BYTES = 256 * 1024
    val SECRET = Regex("""(ghp_[A-Za-z0-9]{30,}|github_pat_[A-Za-z0-9_]{30,}|AKIA[0-9A-Z]{16}|-----BEGIN (RSA|OPENSSH|EC|PRIVATE) KEY-----)""")

    /** Resolves [rel] inside [root]; rejects traversal and the .git directory. */
    fun safe(root: File, rel: String): File {
        require(rel.isNotBlank() && !rel.contains('\u0000')) { "Path cannot be empty" }
        require(!rel.startsWith("/")) { "Absolute paths are not allowed: $rel" }
        val parts = rel.split('/', '\\').filter { it.isNotEmpty() && it != "." }
        require(parts.isNotEmpty() && ".." !in parts) { "Path traversal is not allowed: $rel" }
        require(parts.none { it.equals(".git", true) }) { "The .git directory is protected" }
        return File(root, parts.joinToString("/"))
    }

    /** Extracts a ZIP and returns the project root (flattened when it wraps a single folder). */
    fun unzip(input: InputStream, dest: File, flatten: Boolean): File {
        dest.mkdirs()
        val base = dest.canonicalPath + File.separator
        var total = 0L
        ZipInputStream(input.buffered()).use { zip ->
            while (true) {
                val e = zip.nextEntry ?: break
                val out = File(dest, e.name)
                if (!out.canonicalPath.startsWith(base)) continue // zip-slip
                if (e.isDirectory) out.mkdirs() else {
                    out.parentFile?.mkdirs()
                    out.outputStream().use { total += zip.copyTo(it) }
                    require(total < 2L * 1024 * 1024 * 1024) { "Archive is too large" }
                }
            }
        }
        val children = dest.listFiles().orEmpty().filter { it.name != "__MACOSX" }
        return if (flatten && children.size == 1 && children[0].isDirectory) children[0] else dest
    }

    fun matchesIgnore(path: String, patterns: List<String>): Boolean {
        val lower = path.lowercase()
        return patterns.map { it.trim().lowercase() }.filter { it.isNotEmpty() }.any { p ->
            if (p.endsWith("/")) lower.startsWith(p) || lower.contains("/$p") else lower == p || lower.endsWith("/$p")
        }
    }

    fun detectSecret(file: File): String? {
        val n = file.name.lowercase()
        if (n == ".env" || (n.startsWith(".env.") && !n.endsWith(".example") && !n.endsWith(".sample")) || n.endsWith(".pem") || n == "id_rsa")
            return "Sensitive filename (.env / key)"
        return if (SECRET.containsMatchIn(head(file, SCAN_BYTES).toString(Charsets.ISO_8859_1))) "Possible secret/token pattern" else null
    }

    private fun head(file: File, max: Int): ByteArray = runCatching {
        file.inputStream().use { s ->
            val buf = ByteArray(minOf(max.toLong(), file.length()).toInt())
            var n = 0
            while (n < buf.size) { val r = s.read(buf, n, buf.size - n); if (r < 0) break; n += r }
            buf.copyOf(n)
        }
    }.getOrDefault(ByteArray(0))

    fun preview(file: File, max: Int = 200_000): String {
        val b = head(file, max)
        return if (b.contains(0.toByte())) "[Binary file — preview unavailable]" else b.toString(Charsets.UTF_8)
    }

    fun scan(root: File, ignore: List<String>, statuses: Map<String, FileStatus>, scanSecrets: Boolean): List<FileEntry> {
        val isGit = File(root, ".git").exists()
        val ignoredDirs = statuses.filter { it.value == FileStatus.Ignored && it.key.endsWith("/") }.keys
        val out = root.walkTopDown().onEnter { it.name != ".git" }.filter { it.isFile }.map { f ->
            val rel = f.relativeTo(root).invariantSeparatorsPath
            val ignored = matchesIgnore(rel, ignore)
            val status = when {
                ignored -> FileStatus.Ignored
                statuses[rel] != null -> statuses.getValue(rel)
                !isGit -> FileStatus.Untracked
                ignoredDirs.any { rel.startsWith(it) } -> FileStatus.Ignored
                else -> FileStatus.Unchanged
            }
            val secret = if (scanSecrets && !ignored) detectSecret(f) else null
            val large = f.length() >= LARGE
            FileEntry(rel, f.length(), status, status != FileStatus.Ignored && secret == null && !large, secret, large)
        }.toMutableList()
        statuses.filter { it.value == FileStatus.Deleted && !File(root, it.key).exists() }
            .forEach { out += FileEntry(it.key, 0, FileStatus.Deleted, true) }
        return out.sortedBy { it.path }
    }

    fun suggestMessage(files: List<FileEntry>): String {
        val sel = files.filter { it.selected }
        if (sel.isEmpty()) return "chore: update files"
        val new = setOf(FileStatus.Added, FileStatus.Untracked)
        if (sel.size == 1) {
            val f = sel[0]
            return when {
                f.status in new -> "feat: add ${f.path}"
                f.status == FileStatus.Deleted -> "chore: remove ${f.path}"
                else -> "chore: update ${f.path}"
            }
        }
        val (prefix, action) = when {
            sel.all { it.status in new } -> "feat" to "add"
            sel.all { it.status == FileStatus.Deleted } -> "chore" to "remove"
            sel.all { it.status == FileStatus.Modified } -> "fix" to "update"
            else -> "chore" to "update"
        }
        val top = sel[0].path.substringBefore('/')
        val scope = if (sel.all { it.path.startsWith("$top/") }) "($top)" else ""
        return "$prefix$scope: $action ${sel.size} files"
    }

    fun applyPrefix(message: String, prefix: String): String {
        val m = message.trim()
        val rest = Regex("""^(feat|fix|chore|refactor|docs|test|style)(\([^)]*\))?: """).replace(m, "")
        return "$prefix: $rest"
    }

    fun gitignoreTemplate(kind: String) = when (kind) {
        "rust" -> "/target\n.env\n*.log\n.DS_Store\n"
        "node" -> "node_modules/\ndist/\n.next/\n.env\n.env.*\n*.log\n.DS_Store\n"
        "python" -> "__pycache__/\n*.py[cod]\n.venv/\nvenv/\n.env\n*.log\n.DS_Store\n"
        else -> ".env\n.env.*\n*.key\n*.pem\n*.log\nnode_modules/\ntarget/\ndist/\n.DS_Store\nThumbs.db\n"
    }
}
