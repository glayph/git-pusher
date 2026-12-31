package com.gitpushstudio

import org.eclipse.jgit.diff.RawText
import org.eclipse.jgit.diff.RawTextComparator
import org.eclipse.jgit.merge.MergeAlgorithm
import org.eclipse.jgit.merge.MergeFormatter

/** Patch text is handled as ISO-8859-1 so that every byte survives a round trip. */
data class Hunk(val oldStart: Int, val newStart: Int, val header: String, val lines: List<String>)
data class FilePatch(
    val oldPath: String?, val newPath: String?, val hunks: List<Hunk>,
    val oldBlob: String?, val newBlob: String?, val binary: Boolean, val executable: Boolean,
) {
    val path get() = newPath ?: oldPath ?: "?"
    val badge get() = when { oldPath == null -> "A"; newPath == null -> "D"; oldPath.substringAfter('/') != newPath.substringAfter('/') -> "R"; else -> "M" }
    val additions get() = hunks.sumOf { h -> h.lines.count { it.startsWith("+") } }
    val deletions get() = hunks.sumOf { h -> h.lines.count { it.startsWith("-") } }
}
data class Mail(val author: String?, val date: String?, val subject: String?, val body: String, val diff: String)
data class Patch(val name: String, val raw: String, val mails: List<Mail>, val files: List<FilePatch>, val secret: String?) {
    val isMbox get() = mails.any { it.subject != null }
    val subject get() = mails.firstOrNull()?.subject
    val author get() = mails.firstOrNull()?.author
    val body get() = mails.firstOrNull()?.body.orEmpty()
    fun suggestedMessage() = subject?.let { utf8(it) }?.takeIf { it.isNotBlank() }
        ?: "fix: apply ${name.substringBeforeLast('.').replace('-', ' ').replace('_', ' ')}"
}
fun utf8(latin: String) = latin.toByteArray(Charsets.ISO_8859_1).toString(Charsets.UTF_8)

data class ApplyOptions(val strip: Int = 1, val reverse: Boolean = false, val ignoreWs: Boolean = false, val threeWay: Boolean = true)
data class Change(val path: String, val content: String?, val executable: Boolean = false)
class PatchException(message: String) : Exception(message)

object Patches {
    private val HUNK = Regex("""^@@ -(\d+)(?:,(\d+))? \+(\d+)(?:,(\d+))? @@.*""")
    private val MBOX = Regex("""^From [0-9a-f]{40} .*""")

    fun parse(name: String, raw: String, scanSecrets: Boolean = true): Patch {
        val mails = splitMails(raw)
        val files = mails.flatMap { parseDiff(it.diff) }
        val secret = if (scanSecrets && raw.lineSequence().any { it.startsWith("+") && !it.startsWith("+++ ") && Scanner.SECRET.containsMatchIn(it) })
            "Possible secret/token in an added line" else null
        return Patch(name, raw, mails, files, secret)
    }

    private fun splitMails(raw: String): List<Mail> {
        val lines = raw.split('\n')
        val starts = lines.indices.filter { MBOX.matches(lines[it].trimEnd('\r')) }
        if (starts.isEmpty()) {
            return if (lines.any { it.startsWith("Subject: ") }) listOf(mail(lines)) else listOf(Mail(null, null, null, "", raw))
        }
        return starts.mapIndexed { i, s -> mail(lines.subList(s + 1, starts.getOrElse(i + 1) { lines.size })) }
    }

    private fun mail(lines: List<String>): Mail {
        val headers = mutableMapOf<String, String>()
        var i = 0
        var last: String? = null
        while (i < lines.size && lines[i].trimEnd('\r').isNotEmpty()) {
            val l = lines[i].trimEnd('\r')
            if ((l.startsWith(" ") || l.startsWith("\t")) && last != null) headers[last] = headers[last] + " " + l.trim()
            else if (l.contains(": ")) { last = l.substringBefore(": "); headers[last] = l.substringAfter(": ") }
            i++
        }
        i++
        val body = StringBuilder()
        while (i < lines.size && lines[i].trimEnd('\r') != "---" && !lines[i].startsWith("diff --git ")) body.appendLine(lines[i++].trimEnd('\r'))
        var end = lines.size
        for (j in end - 1 downTo i) if (lines[j].trimEnd('\r') == "-- ") { end = j; break }
        val diff = if (i < end) lines.subList(i, end).joinToString("\n") + "\n" else ""
        val subject = headers["Subject"]?.let { decodeWord(it).replace(Regex("""^\[[^]]*PATCH[^]]*]\s*""", RegexOption.IGNORE_CASE), "") }
        return Mail(headers["From"]?.let(::decodeWord), headers["Date"], subject, body.toString().trim(), diff)
    }

    /** Decodes RFC 2047 words (=?UTF-8?q?..?=) back to raw UTF-8 bytes held as Latin-1. */
    private fun decodeWord(s: String): String = Regex("""=\?[^?]+\?([qQbB])\?([^?]*)\?=(\s+(?==\?))?""").replace(s) { m ->
        val data = m.groupValues[2]
        if (m.groupValues[1].lowercase() == "b") java.util.Base64.getDecoder().decode(data).toString(Charsets.ISO_8859_1)
        else Regex("=([0-9A-Fa-f]{2})").replace(data.replace('_', ' ')) { it.groupValues[1].toInt(16).toChar().toString() }
    }

    private fun cleanPath(s: String, strip: Int): String? {
        val p = s.substringBefore('\t').trimEnd('\r').trim().removeSurrounding("\"")
        if (p == "/dev/null") return null
        val parts = p.split('/')
        return parts.drop(minOf(strip, parts.size - 1)).joinToString("/")
    }

    /** Paths are stored unstripped ("a/x"); [strip] is applied when the patch is applied. */
    fun parseDiff(diff: String): List<FilePatch> {
        val lines = diff.split('\n')
        val out = mutableListOf<FilePatch>()
        var i = 0
        while (i < lines.size) {
            val git = lines[i].startsWith("diff --git ")
            val plain = lines[i].startsWith("--- ") && lines.getOrNull(i + 1)?.startsWith("+++ ") == true
            if (!git && !plain) { i++; continue }
            var old: String? = null; var new: String? = null
            var isNew = false; var isDel = false; var binary = false; var exec = false
            var oldBlob: String? = null; var newBlob: String? = null
            if (git) {
                val rest = lines[i].trimEnd('\r').removePrefix("diff --git ")
                val cut = rest.indexOf(" b/")
                if (cut > 0) { old = rest.substring(0, cut); new = rest.substring(cut + 1) }
                i++
                while (i < lines.size && !lines[i].startsWith("diff --git ") && !lines[i].startsWith("@@ ")) {
                    val l = lines[i].trimEnd('\r')
                    when {
                        l.startsWith("new file mode") -> { isNew = true; exec = l.endsWith("755") }
                        l.startsWith("new mode") -> exec = l.endsWith("755")
                        l.startsWith("deleted file mode") -> isDel = true
                        l.startsWith("rename from ") -> old = "a/" + l.removePrefix("rename from ")
                        l.startsWith("rename to ") -> new = "b/" + l.removePrefix("rename to ")
                        l.startsWith("index ") -> l.removePrefix("index ").substringBefore(' ').split("..").let { if (it.size == 2) { oldBlob = it[0]; newBlob = it[1] } }
                        l.startsWith("GIT binary patch") || l.startsWith("Binary files") -> binary = true
                        l.startsWith("--- ") -> old = l.removePrefix("--- ")
                        l.startsWith("+++ ") -> new = l.removePrefix("+++ ")
                    }
                    i++
                }
            } else {
                old = lines[i].removePrefix("--- "); new = lines[i + 1].removePrefix("+++ "); i += 2
            }
            val hunks = mutableListOf<Hunk>()
            while (i < lines.size) {
                val m = HUNK.matchEntire(lines[i].trimEnd('\r')) ?: break
                var oldLeft = m.groupValues[2].ifEmpty { "1" }.toInt()
                var newLeft = m.groupValues[4].ifEmpty { "1" }.toInt()
                val header = lines[i++].trimEnd('\r')
                val body = mutableListOf<String>()
                while (i < lines.size && (oldLeft > 0 || newLeft > 0 || lines[i].startsWith("\\"))) {
                    val l = lines[i].ifEmpty { " " }
                    when (l[0]) {
                        ' ' -> { oldLeft--; newLeft-- }
                        '-' -> oldLeft--
                        '+' -> newLeft--
                        '\\' -> {}
                        else -> throw PatchException("Corrupt patch near: $header")
                    }
                    body += l; i++
                }
                if (oldLeft != 0 || newLeft != 0) throw PatchException("Truncated hunk: $header")
                hunks += Hunk(m.groupValues[1].toInt(), m.groupValues[3].toInt(), header, body)
            }
            if (old?.startsWith("/dev/null") == true) isNew = true
            if (new?.startsWith("/dev/null") == true) isDel = true
            out += FilePatch(if (isNew) null else old, if (isDel) null else new, hunks, oldBlob, newBlob, binary, exec)
        }
        return out
    }

    /** Old and new sides of a hunk; each element keeps its line terminator. */
    private fun sides(h: Hunk, reverse: Boolean): Pair<List<String>, List<String>> {
        val old = mutableListOf<String>(); val new = mutableListOf<String>()
        h.lines.forEachIndexed { i, l ->
            if (l[0] == '\\') return@forEachIndexed
            val text = l.substring(1) + if (h.lines.getOrNull(i + 1)?.startsWith("\\") == true) "" else "\n"
            if (l[0] != '+') old += text
            if (l[0] != '-') new += text
        }
        return if (reverse) new to old else old to new
    }

    private fun splitKeep(s: String): MutableList<String> {
        val out = mutableListOf<String>()
        var start = 0
        while (start < s.length) {
            val n = s.indexOf('\n', start)
            val end = if (n < 0) s.length else n + 1
            out += s.substring(start, end); start = end
        }
        return out
    }

    /** Returns the patched text, or the line number of the first hunk that does not apply. */
    private fun applyHunks(content: String, hunks: List<Hunk>, opt: ApplyOptions): Pair<String?, Int> {
        val lines = splitKeep(content)
        var offset = 0
        var floor = 0
        fun norm(s: String) = if (opt.ignoreWs) s.filterNot { it.isWhitespace() } else s
        for (h in hunks) {
            val (old, new) = sides(h, opt.reverse)
            val start = if (opt.reverse) h.newStart else h.oldStart
            val want = (if (old.isEmpty()) start else start - 1) + offset
            fun fits(at: Int) = at >= floor && at + old.size <= lines.size && old.indices.all { norm(lines[at + it]) == norm(old[it]) }
            val at = (0..lines.size).asSequence().flatMap { d -> if (d == 0) sequenceOf(want) else sequenceOf(want - d, want + d) }
                .firstOrNull(::fits) ?: return null to start
            val window = lines.subList(at, at + old.size)
            window.clear()
            lines.addAll(at, new)
            offset += at - want + new.size - old.size
            floor = at + new.size
        }
        return lines.joinToString("") to 0
    }

    private fun merge3(base: String, ours: String, theirs: String): String? {
        fun raw(s: String) = RawText(s.toByteArray(Charsets.ISO_8859_1))
        val result = MergeAlgorithm().merge(RawTextComparator.DEFAULT, raw(base), raw(ours), raw(theirs))
        if (result.containsConflicts()) return null
        val out = java.io.ByteArrayOutputStream()
        MergeFormatter().formatMerge(out, result, listOf("base", "ours", "theirs"), Charsets.ISO_8859_1)
        return out.toString("ISO-8859-1")
    }

    /**
     * Computes the result of applying [files] without touching disk, so a failure changes nothing.
     * [read] returns current file content, [blob] resolves an abbreviated blob id for 3-way fallback.
     */
    fun apply(files: List<FilePatch>, opt: ApplyOptions, read: (String) -> String?, blob: (String) -> String? = { null }): List<Change> {
        if (files.isEmpty()) throw PatchException("No file changes found in patch")
        val overlay = LinkedHashMap<String, Change>()
        val errors = mutableListOf<String>()
        fun current(p: String) = if (p in overlay) overlay.getValue(p).content else read(p)
        for (f in files) {
            var from = f.oldPath?.let { cleanPath(it, opt.strip) }
            var to = f.newPath?.let { cleanPath(it, opt.strip) }
            if (opt.reverse) from = to.also { to = from }
            val name = to ?: from!!
            if (f.binary) { errors += "$name: binary patches are not supported"; continue }
            val source = if (from == null) "" else current(from)
            if (source == null) { errors += "$name: file not found"; continue }
            if (from == null && current(name) != null) { errors += "$name: already exists"; continue }
            var (result, line) = applyHunks(source, f.hunks, opt)
            if (result == null && opt.threeWay) {
                val base = (if (opt.reverse) f.newBlob else f.oldBlob)?.let(blob)
                val theirs = base?.let { applyHunks(it, f.hunks, opt).first }
                if (base != null && theirs != null) result = merge3(base, source, theirs)
            }
            if (result == null) { errors += "$name:$line: patch does not apply"; continue }
            if (to == null) {
                if (result.isNotEmpty()) { errors += "$name: deletion does not match file content"; continue }
                overlay[from!!] = Change(from!!, null)
            } else {
                if (from != null && from != to) overlay[from!!] = Change(from!!, null)
                overlay[to!!] = Change(to!!, result, f.executable)
            }
        }
        if (errors.isNotEmpty()) throw PatchException(errors.joinToString("\n"))
        return overlay.values.toList()
    }
}
