package com.gitpushstudio

import android.app.Application
import android.net.Uri
import android.provider.OpenableColumns
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.documentfile.provider.DocumentFile
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File

enum class Tab(val label: String) { Files("Files"), Editor("Editor"), Push("Push"), History("History"), Repo("Repo") }
enum class RepoPage(val label: String) { Actions("Actions"), Branches("Branches"), Stashes("Stashes"), Settings("Settings"), Release("PR & Release"), New("New repo") }

class AppViewModel(app: Application) : AndroidViewModel(app) {
    private val store = Store(app)
    private val projects = File(app.filesDir, "projects").apply { mkdirs() }

    var cfg by mutableStateOf(store.load()); private set
    var token by mutableStateOf<String?>(null); private set
    var busy by mutableStateOf(false); private set
    var logs by mutableStateOf(listOf(LogEntry(LogLevel.Info, "Ready"))); private set
    var lastUrl by mutableStateOf<String?>(null); private set
    var tab by mutableStateOf(Tab.Files)
    var repoPage by mutableStateOf(RepoPage.Actions)
    var consoleOpen by mutableStateOf(false)
    var settingsOpen by mutableStateOf(false)
    var paletteOpen by mutableStateOf(false)

    var projectDir by mutableStateOf<File?>(null); private set
    var files by mutableStateOf(listOf<FileEntry>()); private set
    var filter by mutableStateOf(FileFilter.All)
    var search by mutableStateOf("")
    var viewing by mutableStateOf<String?>(null); private set
    var preview by mutableStateOf(""); private set
    var diff by mutableStateOf(""); private set
    var commits by mutableStateOf(listOf<Commit>()); private set
    var detail by mutableStateOf<CommitDetail?>(null)
    var branches by mutableStateOf(listOf<Branch>()); private set
    var stashes by mutableStateOf(listOf<String>()); private set

    var repos by mutableStateOf(listOf<Repo>()); private set
    var repo by mutableStateOf<Repo?>(null); private set
    var remoteBranches by mutableStateOf(listOf<String>()); private set
    var remoteTree by mutableStateOf(listOf<TreeEntry>()); private set
    var settings by mutableStateOf<RepoSettings?>(null)
    var runs by mutableStateOf(listOf<Run>()); private set

    var remote by mutableStateOf("origin")
    var branch by mutableStateOf(cfg.defaultBranch)
    var mode by mutableStateOf(PushMode.Direct)
    var message by mutableStateOf("")
    var description by mutableStateOf("")
    var amend by mutableStateOf(false)
    var tag by mutableStateOf("")

    var patchMode by mutableStateOf(false)
    var patches by mutableStateOf(listOf<Patch>()); private set
    var patchIndex by mutableStateOf(0)
    var useAm by mutableStateOf(false)
    var remoteClone by mutableStateOf(true)
    var options by mutableStateOf(ApplyOptions())

    var tabs by mutableStateOf(listOf<EditorTab>()); private set
    var tabIndex by mutableStateOf(0)

    init {
        System.setProperty("user.home", app.filesDir.absolutePath)
        org.eclipse.jgit.util.FS.DETECTED.setUserHome(app.filesDir)
        cfg.active?.let { token = store.token(it) }
        if (token != null) refreshRepos()
    }

    @Synchronized
    fun log(level: LogLevel, msg: String) {
        // Never let a token reach the log view or clipboard.
        val clean = token?.let { msg.replace(it, "***") } ?: msg
        logs = (logs + LogEntry(level, clean)).takeLast(500)
    }
    fun clearLog() { logs = emptyList() }
    fun update(c: Config) { cfg = c; store.save(c) }

    /** Runs one operation at a time off the main thread; [done] runs on the main thread. */
    private fun <T> task(console: Boolean = false, work: suspend () -> T, done: (T) -> Unit = {}) {
        if (busy) { log(LogLevel.Warning, "Another operation is running"); return }
        busy = true
        if (console) consoleOpen = true
        viewModelScope.launch {
            try {
                val result = withContext(Dispatchers.IO) { work() }
                busy = false
                done(result)
            } catch (e: Throwable) {
                log(LogLevel.Error, e.message ?: e.javaClass.simpleName)
                busy = false
                consoleOpen = true
                rescan()
            }
        }
    }
    private fun gitOp(work: () -> String) = task(console = true, work = { work() }) { log(LogLevel.Success, it); rescan() }
    private fun api(): GitHubApi = GitHubApi(token ?: run { settingsOpen = true; error("Add a GitHub account first") })
    private fun <T> apiTask(work: (GitHubApi) -> T, done: (T) -> Unit) {
        if (token == null) { settingsOpen = true; return }
        task(work = { work(api()) }, done = done)
    }

    // ── Accounts and repositories ──
    fun addAccount(value: String) {
        val t = value.trim()
        task(work = { val a = GitHubApi(t); a.verify() to a.repos() }) { (user, list) ->
            val (login, scopes) = user
            store.storeToken(login, t)
            update(cfg.copy(accounts = cfg.accounts.filter { it.id != login } + Account(login, login, scopes), active = login))
            token = t; repos = list; settingsOpen = false
            log(LogLevel.Success, "Connected @$login")
        }
    }
    private fun clearRepo() { repos = emptyList(); repo = null; remoteTree = emptyList(); settings = null; runs = emptyList() }
    fun switchAccount(id: String) {
        val t = store.token(id) ?: return log(LogLevel.Error, "No stored token for $id")
        token = t; update(cfg.copy(active = id)); clearRepo(); refreshRepos()
    }
    fun disconnect() { token = null; update(cfg.copy(active = null)); clearRepo() }
    fun removeAccount(id: String) {
        store.deleteToken(id)
        if (cfg.active == id) disconnect()
        update(cfg.copy(accounts = cfg.accounts.filter { it.id != id }))
    }
    fun refreshRepos() = apiTask({ it.repos() }) { repos = it }
    fun selectRepo(r: Repo) {
        repo = r; branch = if (projectDir?.let { GitEngine.isRepo(it) } == true) branch else r.defaultBranch
        remoteTree = emptyList(); settings = null; runs = emptyList(); remoteBranches = emptyList()
        update(cfg.copy(recentRepos = (listOf(r.fullName) + cfg.recentRepos).distinct().take(5)))
        apiTask({ it.branches(r.fullName) }) { remoteBranches = it }
    }
    private fun needRepo(): Repo? = repo.also { if (it == null) log(LogLevel.Warning, "Select a repository first") }

    // ── Projects ──
    private fun displayName(uri: Uri): String {
        val app = getApplication<Application>()
        app.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use {
            if (it.moveToFirst()) return it.getString(0).replace('/', '_')
        }
        return uri.lastPathSegment?.substringAfterLast('/') ?: "file"
    }
    private fun input(uri: Uri) = getApplication<Application>().contentResolver.openInputStream(uri) ?: error("Cannot open file")
    private fun fresh(name: String): File {
        val clean = name.replace(Regex("[^\\p{L}\\p{N}._-]"), "_").trim('.').ifEmpty { "project" }
        return generateSequence(1) { it + 1 }.map { File(projects, if (it == 1) clean else "$clean-$it") }.first { !it.exists() }
    }

    fun open(dir: File) {
        projectDir = dir; viewing = null; detail = null; tabs = tabs.filter { it.remote }; tabIndex = 0
        update(cfg.copy(recentProjects = (listOf(dir.absolutePath) + cfg.recentProjects).distinct().take(10)))
        GitEngine.currentBranch(dir)?.let { branch = it }
        rescan()
    }
    fun deleteProject(path: String) {
        val f = File(path)
        if (f.absolutePath.startsWith(projects.absolutePath)) {
            var top = f
            while (top.parentFile != null && top.parentFile != projects) top = top.parentFile!!
            top.deleteRecursively()
        }
        if (projectDir?.absolutePath == path) { projectDir = null; files = emptyList() }
        update(cfg.copy(recentProjects = cfg.recentProjects - path))
    }

    fun openFolder(uri: Uri) = task(work = {
        val app = getApplication<Application>()
        val root = DocumentFile.fromTreeUri(app, uri) ?: error("Cannot open folder")
        val dest = fresh(root.name ?: "folder").apply { mkdirs() }
        fun copy(src: DocumentFile, to: File) {
            for (child in src.listFiles()) {
                val name = child.name ?: continue
                if (name == "." || name == ".." || name.contains('/')) continue
                val out = File(to, name)
                if (child.isDirectory) { out.mkdirs(); copy(child, out) }
                else input(child.uri).use { i -> out.outputStream().use { i.copyTo(it) } }
            }
        }
        copy(root, dest)
        dest
    }) { open(it) }

    /** Patches load into the patch queue; a ZIP or loose files become a project. */
    fun openUris(uris: List<Uri>) {
        if (uris.isEmpty()) return
        task(work = {
            val (p, others) = uris.map { it to displayName(it) }.partition { (_, n) -> n.endsWith(".patch", true) || n.endsWith(".diff", true) }
            val parsed = p.map { (u, n) -> Patches.parse(n, input(u).use { it.readBytes() }.toString(Charsets.ISO_8859_1), cfg.scanSecrets) }
            val dir = when {
                others.isEmpty() -> null
                others.size == 1 && others[0].second.endsWith(".zip", true) ->
                    Scanner.unzip(input(others[0].first), fresh(others[0].second.dropLast(4)), cfg.flattenZip)
                else -> fresh(if (others.size == 1) others[0].second else "files").apply {
                    mkdirs()
                    others.forEach { (u, n) -> input(u).use { i -> Scanner.safe(this, n).outputStream().use { i.copyTo(it) } } }
                }
            }
            parsed to dir
        }) { (parsed, dir) ->
            dir?.let { open(it); tab = Tab.Files }
            if (parsed.isNotEmpty()) addPatches(parsed)
        }
    }

    fun cloneSelected() {
        val r = needRepo() ?: return
        task(console = true, work = {
            val dest = fresh(r.fullName.substringAfter('/'))
            try { GitEngine.clone(r.cloneUrl, null, dest, token ?: error("No token"), ::log) } catch (e: Throwable) { dest.deleteRecursively(); throw e }
            dest
        }) { open(it); consoleOpen = false; tab = Tab.Files }
    }

    fun rescan() {
        val dir = projectDir ?: return
        val ignore = cfg.profiles.getOrNull(cfg.profile)?.ignore ?: DEFAULT_IGNORE
        val scanSecrets = cfg.scanSecrets
        viewModelScope.launch {
            try {
                val result = withContext(Dispatchers.IO) {
                    val scanned = Scanner.scan(dir, ignore, GitEngine.status(dir), scanSecrets)
                    Triple(scanned, GitEngine.commits(dir), GitEngine.branches(dir) to GitEngine.stashes(dir))
                }
                if (projectDir != dir) return@launch
                val old = files.associate { it.path to it.selected }
                files = result.first.map { f -> old[f.path]?.let { f.copy(selected = it && !f.large) } ?: f }
                commits = result.second; branches = result.third.first; stashes = result.third.second
                viewing?.let { show(it) }
            } catch (e: Exception) { log(LogLevel.Error, "Scan failed: ${e.message}") }
        }
    }

    fun show(path: String?) {
        viewing = path
        val dir = projectDir ?: return
        if (path == null) return
        viewModelScope.launch {
            val r = withContext(Dispatchers.IO) {
                runCatching { Scanner.preview(Scanner.safe(dir, path)) to GitEngine.diff(dir, path) }.getOrDefault("" to "")
            }
            preview = r.first; diff = r.second
        }
    }

    fun toggle(path: String) { files = files.map { if (it.path == path && !it.large) it.copy(selected = !it.selected) else it } }
    fun select(kind: String) {
        files = files.map {
            val safe = it.secret == null && !it.large && it.status != FileStatus.Ignored
            it.copy(selected = when (kind) {
                "all" -> safe
                "changed" -> safe && it.status != FileStatus.Unchanged
                else -> false
            })
        }
    }

    private fun fileOp(label: String, work: (File) -> Unit) {
        val dir = projectDir ?: return log(LogLevel.Warning, "Open a project first")
        task(work = { work(dir) }) { log(LogLevel.Success, label); rescan() }
    }
    fun createFile(path: String) = fileOp("Created $path") { d ->
        val f = Scanner.safe(d, path); require(!f.exists()) { "File already exists" }; f.parentFile?.mkdirs(); f.writeText("")
    }
    fun createFolder(path: String) = fileOp("Created folder $path") { Scanner.safe(it, path).mkdirs() }
    fun rename(from: String, to: String) = fileOp("Renamed $from to $to") { d ->
        val target = Scanner.safe(d, to); require(!target.exists()) { "Destination exists" }
        target.parentFile?.mkdirs(); check(Scanner.safe(d, from).renameTo(target)) { "Rename failed" }
    }
    fun delete(path: String) = fileOp("Deleted $path") { Scanner.safe(it, path).deleteRecursively(); viewing = null }
    fun duplicate(path: String) = fileOp("Duplicated $path") { d ->
        val src = Scanner.safe(d, path)
        val ext = src.extension.let { if (it.isEmpty() || src.name.startsWith(".")) "" else ".$it" }
        val dest = generateSequence(1) { it + 1 }.map { File(src.parentFile, "${src.name.removeSuffix(ext)}-copy$it$ext") }.first { !it.exists() }
        src.copyTo(dest)
    }
    fun addIgnore(pattern: String) = fileOp("Added '$pattern' to .gitignore") { d ->
        val f = File(d, ".gitignore")
        val old = if (f.exists()) f.readText() else ""
        if (old.lines().none { it.trim() == pattern }) f.writeText(old + (if (old.isEmpty() || old.endsWith("\n")) "" else "\n") + pattern + "\n")
    }
    fun gitignoreTemplate(kind: String) = fileOp("Wrote $kind .gitignore") { File(it, ".gitignore").writeText(Scanner.gitignoreTemplate(kind)) }

    fun exportZip(uri: Uri) = fileOp("Exported ZIP") { d ->
        val out = getApplication<Application>().contentResolver.openOutputStream(uri, "wt") ?: error("Cannot write")
        java.util.zip.ZipOutputStream(out.buffered()).use { zip ->
            d.walkTopDown().filter { it.isFile }.forEach { f ->
                zip.putNextEntry(java.util.zip.ZipEntry(f.relativeTo(d).invariantSeparatorsPath))
                f.inputStream().use { it.copyTo(zip) }
                zip.closeEntry()
            }
        }
    }
    fun writeText(uri: Uri, text: String) = task(work = {
        getApplication<Application>().contentResolver.openOutputStream(uri, "wt")?.use { it.write(text.toByteArray()) } ?: error("Cannot write")
    }) { log(LogLevel.Success, "Exported patch") }

    // ── Push ──
    private fun identity(): Identity {
        val user = cfg.active.orEmpty()
        val hasRepoConfig = projectDir?.let { GitEngine.isRepo(it) } == true
        return Identity(cfg.authorName.ifBlank { if (hasRepoConfig) "" else user },
            cfg.authorEmail.ifBlank { if (hasRepoConfig || user.isEmpty()) "" else "$user@users.noreply.github.com" })
    }

    fun missing(): List<String> = buildList {
        if (token == null) add("GitHub token")
        if (!(patchMode && !remoteClone) && repo == null) add("repository")
        if (patchMode) { if (patches.isEmpty()) add("patch") } else {
            if (projectDir == null) add("project")
            if (files.none { it.selected }) add("selected files")
            if (message.isBlank()) add("commit message")
        }
        if (branch.isBlank()) add("branch")
        if (mode == PushMode.BranchPr && branch.trim() == repo?.defaultBranch) add("new branch name")
    }

    fun push(dryRun: Boolean, localOnly: Boolean = false) {
        if (patchMode) return pushPatches(dryRun, localOnly)
        val need = missing().filter { !(dryRun && it == "commit message") }
        if (need.isNotEmpty()) return log(LogLevel.Warning, "Missing: ${need.joinToString()}")
        val r = repo!!
        val t = token!!
        val req = PushRequest(projectDir!!, remote.trim(), r.cloneUrl, branch.trim(), mode, message.trim(), description, amend, dryRun,
            identity(), files.filter { it.selected }.map { it.path }, tag.trim().ifEmpty { null }, t)
        val title = message.trim()
        task(console = true, work = {
            val summary = GitEngine.executePush(req, ::log)
            if (!dryRun && req.mode == PushMode.BranchPr) pullRequest(r, title, req.branch)
            summary
        }) { log(LogLevel.Success, it); if (!dryRun) { amend = false; tag = "" }; rescan() }
    }

    private fun pullRequest(r: Repo, title: String, head: String) {
        runCatching { api().createPr(r.fullName, title, head, r.defaultBranch, "") }
            .onSuccess { lastUrl = it; log(LogLevel.Success, "Pull request: $it") }
            .onFailure { log(LogLevel.Warning, "PR error: ${it.message}") }
    }

    private fun pushPatches(dryRun: Boolean, localOnly: Boolean) {
        if (patches.isEmpty()) return log(LogLevel.Warning, "Load a .patch or .diff file first")
        val r = repo
        if (!localOnly && (r == null || token == null)) return log(LogLevel.Warning, "Select a repository")
        if (!localOnly && mode == PushMode.BranchPr && branch.trim() == r!!.defaultBranch) return log(LogLevel.Warning, "Type a new branch name first")
        val title = message.trim().ifEmpty { patches[0].suggestedMessage() }
        val req = PatchRequest(patches, !localOnly && remoteClone, projectDir, File(getApplication<Application>().cacheDir, "patch-clone"),
            remote.trim(), r?.cloneUrl.orEmpty(), r?.defaultBranch ?: branch, branch.trim(), mode, useAm, options,
            title, description, amend, dryRun, localOnly, identity(), tag.trim().ifEmpty { null }, token.orEmpty())
        task(console = true, work = {
            val summary = GitEngine.executePatch(req, ::log)
            if (!dryRun && !localOnly && req.mode == PushMode.BranchPr) pullRequest(r!!, title, req.branch)
            summary
        }) { log(LogLevel.Success, it); rescan() }
    }

    fun applyProfile(i: Int) {
        val p = cfg.profiles.getOrNull(i) ?: return
        update(cfg.copy(profile = i)); remote = p.remote; branch = p.branch; mode = p.mode; rescan()
    }
    fun saveProfile(ignore: List<String>) {
        val name = branch.trim().ifEmpty { return }
        val p = Profile(name, remote.trim(), name, mode, ignore)
        val list = cfg.profiles.toMutableList()
        val i = list.indexOfFirst { it.name == name }.let { if (it < 0) { list.add(p); list.lastIndex } else { list[it] = p; it } }
        update(cfg.copy(profiles = list, profile = i)); log(LogLevel.Success, "Saved profile $name"); rescan()
    }

    // ── Patches ──
    fun addPatches(new: List<Patch>) {
        if (new.isEmpty()) return
        patches = patches + new; patchIndex = patches.size - new.size
        if (message.isBlank()) message = new[0].suggestedMessage()
        if (description.isBlank()) description = utf8(new[0].body)
        useAm = patches.any { it.isMbox }
        remoteClone = projectDir?.let { GitEngine.isRepo(it) } != true
        patchMode = true; tab = Tab.Push
        log(if (new.any { it.secret != null }) LogLevel.Warning else LogLevel.Success, "Loaded ${new.size} patch(es)")
    }
    fun paste(text: String) {
        if (text.isBlank()) return log(LogLevel.Warning, "Clipboard is empty")
        runCatching { Patches.parse("pasted.patch", (text.trimEnd('\n') + "\n").toByteArray().toString(Charsets.ISO_8859_1), cfg.scanSecrets) }
            .onSuccess { if (it.files.isEmpty()) log(LogLevel.Error, "No diff found in clipboard") else addPatches(listOf(it)) }
            .onFailure { log(LogLevel.Error, "Patch error: ${it.message}") }
    }
    fun removePatch(i: Int) { patches = patches.filterIndexed { n, _ -> n != i }; patchIndex = 0 }
    fun movePatch(i: Int, delta: Int) {
        val j = i + delta
        if (j !in patches.indices) return
        patches = patches.toMutableList().also { java.util.Collections.swap(it, i, j) }; patchIndex = j
    }
    fun clearPatches() { patches = emptyList(); patchIndex = 0 }

    // ── Local git ──
    private fun withDir(work: (File) -> String) {
        val dir = projectDir ?: return log(LogLevel.Warning, "No project loaded")
        gitOp { work(dir) }
    }
    fun fetch() = withDir { GitEngine.fetch(it, token.orEmpty(), ::log) }
    fun pull() = withDir { GitEngine.pull(it, remote, branch, token.orEmpty(), ::log) }
    fun stash() = withDir { GitEngine.stash(it) }
    fun popStash(i: Int = 0, pop: Boolean = true) = withDir { GitEngine.applyStash(it, i, pop) }
    fun dropStash(i: Int) = withDir { GitEngine.dropStash(it, i) }
    fun createBranch(name: String, checkout: Boolean) = withDir { GitEngine.createBranch(it, name, checkout).also { _ -> if (checkout) branch = name.trim() } }
    fun switchBranch(name: String) = withDir { GitEngine.switchBranch(it, name).also { _ -> branch = name } }
    fun renameBranch(old: String, new: String) = withDir { GitEngine.renameBranch(it, old, new) }
    fun deleteBranch(name: String, force: Boolean) = withDir { GitEngine.deleteBranch(it, name, force) }
    fun cherryPick(sha: String) = withDir { GitEngine.cherryPick(it, sha, identity()) }
    fun revert(sha: String) = withDir { GitEngine.revert(it, sha, identity()) }
    fun showCommit(sha: String) { val d = projectDir ?: return; task(work = { GitEngine.detail(d, sha) }) { detail = it } }
    fun commitPatch(sha: String, then: (String) -> Unit) { val d = projectDir ?: return; task(work = { GitEngine.formatPatch(d, sha) }, done = then) }
    fun loadCommitAsPatch(sha: String) = commitPatch(sha) {
        addPatches(listOf(Patches.parse("${sha.take(7)}.patch", it.toByteArray().toString(Charsets.ISO_8859_1), cfg.scanSecrets)))
        remoteClone = true
    }
    fun fullDiff(then: (String) -> Unit) {
        val d = projectDir ?: return
        task(work = { GitEngine.diff(d) }) { if (it.isBlank()) log(LogLevel.Warning, "No uncommitted diff to export") else then(it) }
    }
    fun terminal(command: String) {
        val cmd = command.trim().ifEmpty { return }
        val dir = projectDir ?: return log(LogLevel.Warning, "Open a project to run git commands")
        update(cfg.copy(history = (listOf(cmd) + cfg.history).distinct().take(50)))
        log(LogLevel.Command, "$ git $cmd")
        task(console = true, work = { Terminal.run(dir, cmd, token.orEmpty(), identity(), ::log) }) {
            if (it.isNotBlank()) log(LogLevel.Info, it.take(20000))
            GitEngine.currentBranch(dir)?.let { b -> branch = b }
            rescan()
        }
    }

    // ── GitHub ──
    fun loadTree() { val r = needRepo() ?: return; apiTask({ it.tree(r.fullName, branch.ifBlank { r.defaultBranch }) }) { remoteTree = it } }
    fun loadSettings() { val r = needRepo() ?: return; apiTask({ it.settings(r.fullName) }) { settings = it } }
    fun saveSettings(s: RepoSettings) = apiTask({ it.update(s) }) { settings = it; log(LogLevel.Success, "Repository settings saved") }
    fun loadRuns() { val r = needRepo() ?: return; apiTask({ it.runs(r.fullName) }) { runs = it } }
    fun rerun(id: Long) { val r = needRepo() ?: return; apiTask({ it.rerun(r.fullName, id); it.runs(r.fullName) }) { runs = it; log(LogLevel.Success, "Re-run requested") } }
    fun createPr(title: String, base: String, body: String) {
        val r = needRepo() ?: return
        val head = branch.trim()
        apiTask({ it.createPr(r.fullName, title, head, base, body) }) { lastUrl = it; log(LogLevel.Success, "Pull request: $it"); consoleOpen = true }
    }
    fun createRelease(tag: String, name: String, notes: String) {
        val r = needRepo() ?: return
        apiTask({ it.createRelease(r.fullName, tag, name, notes) }) { lastUrl = it; log(LogLevel.Success, "Release: $it"); consoleOpen = true }
    }
    fun createRepo(name: String, desc: String, private: Boolean) = apiTask({ it.createRepo(name, desc, private) }) {
        repos = listOf(it) + repos; log(LogLevel.Success, "Created ${it.fullName}"); selectRepo(it); tab = Tab.Push
    }

    // ── Editor ──
    private fun openTab(t: EditorTab) {
        val i = tabs.indexOfFirst { it.id == t.id }
        if (i >= 0) tabIndex = i else { tabs = tabs + t; tabIndex = tabs.lastIndex }
        tab = Tab.Editor
    }
    private fun readEditable(f: File): String {
        require(f.length() < 512 * 1024) { "File is too large for the editor (512 KB limit)" }
        return Charsets.UTF_8.newDecoder().decode(java.nio.ByteBuffer.wrap(f.readBytes())).toString()
    }
    fun edit(path: String) {
        val dir = projectDir ?: return
        task(work = { runCatching { readEditable(Scanner.safe(dir, path)) }.getOrElse { error("Cannot edit $path: binary or too large") } }) {
            openTab(EditorTab(path, false, null, it, it))
        }
    }
    fun editRemote(path: String) {
        val r = needRepo() ?: return
        apiTask({ it.file(r.fullName, path, branch.ifBlank { r.defaultBranch }) }) { (text, sha) -> openTab(EditorTab(path, true, sha, text, text)) }
    }
    fun setContent(text: String) { tabs = tabs.mapIndexed { i, t -> if (i == tabIndex) t.copy(content = text) else t } }
    fun closeTab(i: Int) { tabs = tabs.filterIndexed { n, _ -> n != i }; tabIndex = tabIndex.coerceAtMost((tabs.size - 1).coerceAtLeast(0)) }
    fun reloadTab() {
        val t = tabs.getOrNull(tabIndex) ?: return
        closeTab(tabIndex)
        if (t.remote) editRemote(t.path) else edit(t.path)
    }
    private fun markSaved(id: String, content: String, sha: String?) {
        tabs = tabs.map { if (it.id == id) it.copy(saved = content, sha = sha ?: it.sha) else it }
    }
    fun save(andPush: Boolean) {
        val t = tabs.getOrNull(tabIndex) ?: return
        val msg = message.trim().ifEmpty { "chore: update ${t.path}" }
        if (t.remote) {
            val r = needRepo() ?: return
            apiTask({ it.putFile(r.fullName, t.path, t.content, msg, branch.ifBlank { r.defaultBranch }, t.sha) }) {
                markSaved(t.id, t.content, it); log(LogLevel.Success, "Saved ${t.path} to GitHub")
            }
            return
        }
        val dir = projectDir ?: return
        task(work = {
            Scanner.safe(dir, t.path).writeText(t.content)
            Scanner.scan(dir, cfg.profiles.getOrNull(cfg.profile)?.ignore ?: DEFAULT_IGNORE, GitEngine.status(dir), cfg.scanSecrets)
        }) { scanned ->
            markSaved(t.id, t.content, null); log(LogLevel.Success, "Saved ${t.path}")
            files = scanned
            if (andPush) {
                // Push only the saved file, and never one flagged by the scanner.
                files = files.map { it.copy(selected = it.path == t.path && it.secret == null && !it.large) }
                if (message.isBlank()) message = msg
                patchMode = false
                push(false)
            }
        }
    }
    fun createRemoteFile(path: String) {
        val r = needRepo() ?: return
        val b = branch.ifBlank { r.defaultBranch }
        apiTask({ it.putFile(r.fullName, path, "", "feat: create $path", b, null); it.tree(r.fullName, b) }) { remoteTree = it }
    }
    fun deleteRemoteFile(e: TreeEntry) {
        val r = needRepo() ?: return
        val b = branch.ifBlank { r.defaultBranch }
        apiTask({ it.deleteFile(r.fullName, e.path, "chore: delete ${e.path}", b, e.sha); it.tree(r.fullName, b) }) { remoteTree = it }
    }
}
