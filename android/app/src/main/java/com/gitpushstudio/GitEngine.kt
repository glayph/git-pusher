package com.gitpushstudio

import org.eclipse.jgit.api.Git
import org.eclipse.jgit.api.ResetCommand
import org.eclipse.jgit.api.CherryPickResult
import org.eclipse.jgit.diff.DiffEntry
import org.eclipse.jgit.diff.DiffFormatter
import org.eclipse.jgit.lib.BranchTrackingStatus
import org.eclipse.jgit.lib.Constants
import org.eclipse.jgit.lib.ObjectId
import org.eclipse.jgit.lib.PersonIdent
import org.eclipse.jgit.lib.Ref
import org.eclipse.jgit.revwalk.RevCommit
import org.eclipse.jgit.revwalk.RevWalk
import org.eclipse.jgit.transport.RefLeaseSpec
import org.eclipse.jgit.transport.RefSpec
import org.eclipse.jgit.transport.RemoteRefUpdate
import org.eclipse.jgit.transport.UsernamePasswordCredentialsProvider
import org.eclipse.jgit.treewalk.AbstractTreeIterator
import org.eclipse.jgit.treewalk.CanonicalTreeParser
import org.eclipse.jgit.treewalk.EmptyTreeIterator
import org.eclipse.jgit.treewalk.FileTreeIterator
import java.io.ByteArrayOutputStream
import java.io.File
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

data class Identity(val name: String, val email: String)
data class PushRequest(
    val dir: File, val remote: String, val url: String, val branch: String, val mode: PushMode,
    val message: String, val description: String, val amend: Boolean, val dryRun: Boolean,
    val identity: Identity, val files: List<String>, val tag: String?, val token: String,
)
data class PatchRequest(
    val patches: List<Patch>, val remoteClone: Boolean, val localDir: File?, val tempDir: File, val remote: String, val url: String,
    val defaultBranch: String, val branch: String, val mode: PushMode, val useAm: Boolean, val options: ApplyOptions,
    val message: String, val description: String, val amend: Boolean, val dryRun: Boolean, val localOnly: Boolean,
    val identity: Identity, val tag: String?, val token: String,
)
typealias Log = (LogLevel, String) -> Unit

object GitEngine {
    fun isRepo(dir: File) = File(dir, ".git").exists()
    private fun creds(token: String) = UsernamePasswordCredentialsProvider("x-access-token", token)
    private fun <T> open(dir: File, block: (Git) -> T): T {
        require(isRepo(dir)) { "Not a git repository" }
        return Git.open(dir).use(block)
    }

    fun init(dir: File) { Git.init().setDirectory(dir).call().close() }

    fun clone(url: String, branch: String?, dir: File, token: String, depthLog: Log) {
        depthLog(LogLevel.Command, "git clone $url")
        val cmd = Git.cloneRepository().setURI(url).setDirectory(dir).setCredentialsProvider(creds(token))
        if (branch != null) cmd.setBranch("refs/heads/$branch")
        cmd.call().close()
    }

    fun status(dir: File): Map<String, FileStatus> {
        if (!isRepo(dir)) return emptyMap()
        return open(dir) { git ->
            val s = git.status().call()
            val map = HashMap<String, FileStatus>()
            s.ignoredNotInIndex.forEach { map[if (File(dir, it).isDirectory) "$it/" else it] = FileStatus.Ignored }
            s.untracked.forEach { map[it] = FileStatus.Untracked }
            s.added.forEach { map[it] = FileStatus.Added }
            (s.changed + s.modified + s.conflicting).forEach { map[it] = FileStatus.Modified }
            (s.removed + s.missing).forEach { map[it] = FileStatus.Deleted }
            map
        }
    }

    fun currentBranch(dir: File): String? = if (!isRepo(dir)) null else open(dir) { git ->
        val full = git.repository.fullBranch
        full?.takeIf { it.startsWith(Constants.R_HEADS) }?.removePrefix(Constants.R_HEADS)
    }

    private fun tree(git: Git, commit: ObjectId?): AbstractTreeIterator {
        if (commit == null) return EmptyTreeIterator()
        RevWalk(git.repository).use { walk ->
            val t = walk.parseCommit(commit).tree
            return git.repository.newObjectReader().use { CanonicalTreeParser(null, it, t) }
        }
    }

    private fun formatDiff(git: Git, old: AbstractTreeIterator, new: AbstractTreeIterator, keep: (DiffEntry) -> Boolean): Pair<List<DiffEntry>, String> {
        val out = ByteArrayOutputStream()
        DiffFormatter(out).use { f ->
            f.setRepository(git.repository)
            val entries = f.scan(old, new).filter(keep)
            entries.forEach { if (out.size() < 1_000_000) f.format(it) }
            f.flush()
            return entries to out.toString("UTF-8")
        }
    }

    /** Uncommitted changes of tracked files, like `git diff HEAD`. */
    fun diff(dir: File, path: String? = null): String = if (!isRepo(dir)) "" else open(dir) { git ->
        val s = git.status().call()
        val skip = s.untracked + s.ignoredNotInIndex
        formatDiff(git, tree(git, git.repository.resolve("HEAD")), FileTreeIterator(git.repository)) { e ->
            val p = if (e.changeType == DiffEntry.ChangeType.DELETE) e.oldPath else e.newPath
            (path == null || p == path) && skip.none { p == it || p.startsWith("$it/") }
        }.second
    }

    private fun toCommit(c: RevCommit) = Commit(c.name, c.authorIdent.name, c.authorIdent.emailAddress,
        SimpleDateFormat("yyyy-MM-dd", Locale.US).format(c.authorIdent.`when`), c.shortMessage)

    fun commits(dir: File, limit: Int = 50): List<Commit> = if (!isRepo(dir)) emptyList() else open(dir) { git ->
        if (git.repository.resolve("HEAD") == null) emptyList() else git.log().setMaxCount(limit).call().map(::toCommit)
    }

    private fun parse(git: Git, rev: String): RevCommit = RevWalk(git.repository).use {
        it.parseCommit(git.repository.resolve(rev) ?: error("Unknown revision: $rev"))
    }

    fun detail(dir: File, sha: String): CommitDetail = open(dir) { git ->
        val c = parse(git, sha)
        val parent = if (c.parentCount > 0) c.getParent(0) else null
        val (entries, text) = formatDiff(git, tree(git, parent), tree(git, c)) { true }
        CommitDetail(c.name, c.fullMessage.trim(), entries.map {
            it.changeType.name.take(1) to if (it.changeType == DiffEntry.ChangeType.DELETE) it.oldPath else it.newPath
        }, text)
    }

    fun formatPatch(dir: File, sha: String): String {
        val d = detail(dir, sha)
        return open(dir) { git ->
            val c = parse(git, sha)
            val a = c.authorIdent
            val date = SimpleDateFormat("EEE, d MMM yyyy HH:mm:ss Z", Locale.US).apply { timeZone = a.timeZone }.format(a.`when`)
            val body = d.body.substringAfter('\n', "").trim()
            "From ${c.name} Mon Sep 17 00:00:00 2001\nFrom: ${a.name} <${a.emailAddress}>\nDate: $date\n" +
                "Subject: [PATCH] ${c.shortMessage}\n\n${if (body.isEmpty()) "" else "$body\n"}---\n\n${d.diff}-- \ngitpush-studio\n"
        }
    }

    /** Settings first, then existing git config, then the GitHub account. */
    private fun ensureIdentity(git: Git, id: Identity): PersonIdent {
        val cfg = git.repository.config
        val name = id.name.ifBlank { cfg.getString("user", null, "name") ?: "GitPush Studio" }
        val email = id.email.ifBlank { cfg.getString("user", null, "email") ?: "user@users.noreply.github.com" }
        if (cfg.getString("user", null, "name") == null) { cfg.setString("user", null, "name", name); cfg.save() }
        if (cfg.getString("user", null, "email") == null) { cfg.setString("user", null, "email", email); cfg.save() }
        return PersonIdent(name, email)
    }

    fun setRemote(dir: File, name: String, url: String) = open(dir) { git ->
        val cfg = git.repository.config
        cfg.setString("remote", name, "url", url)
        if (cfg.getString("remote", name, "fetch") == null) cfg.setString("remote", name, "fetch", "+refs/heads/*:refs/remotes/$name/*")
        cfg.save()
    }

    private fun setHead(git: Git, ref: String) { git.repository.updateRef(Constants.HEAD).link(ref) }

    private fun remoteRefs(url: String, token: String): Collection<Ref> =
        Git.lsRemoteRepository().setRemote(url).setCredentialsProvider(creds(token)).call()

    private fun checkoutBranch(git: Git, branch: String) {
        if (git.repository.fullBranch == "refs/heads/$branch") return
        val exists = git.repository.findRef("refs/heads/$branch") != null
        git.checkout().setName(branch).setCreateBranch(!exists).call()
    }

    fun push(git: Git, remote: String, branch: String, mode: PushMode, token: String, tag: String?, log: Log) {
        val ref = "refs/heads/$branch"
        log(LogLevel.Command, "git push ${if (mode == PushMode.Force) "--force " else if (mode == PushMode.Lease) "--force-with-lease " else ""}$remote $branch")
        val cmd = git.push().setRemote(remote).setCredentialsProvider(creds(token))
        val force = mode == PushMode.Force || mode == PushMode.Lease
        cmd.setRefSpecs(RefSpec("$ref:$ref").setForceUpdate(force))
        if (mode == PushMode.Force) cmd.setForce(true)
        if (mode == PushMode.Lease) {
            val seen = git.repository.resolve("refs/remotes/$remote/$branch") ?: ObjectId.zeroId()
            cmd.setRefLeaseSpecs(RefLeaseSpec(ref, seen.name))
        }
        fun check(results: Iterable<org.eclipse.jgit.transport.PushResult>) = results.forEach { r ->
            if (r.messages.isNotBlank()) log(LogLevel.Info, r.messages.trim())
            r.remoteUpdates.forEach {
                if (it.status != RemoteRefUpdate.Status.OK && it.status != RemoteRefUpdate.Status.UP_TO_DATE)
                    error("Push rejected: ${it.remoteName} ${it.status} ${it.message.orEmpty()}")
            }
        }
        check(cmd.call())
        val cfg = git.repository.config
        cfg.setString("branch", branch, "remote", remote)
        cfg.setString("branch", branch, "merge", ref)
        cfg.save()
        git.repository.updateRef("refs/remotes/$remote/$branch").apply { setNewObjectId(git.repository.resolve(ref)); forceUpdate() }
        if (tag != null) check(git.push().setRemote(remote).setCredentialsProvider(creds(token))
            .setRefSpecs(RefSpec("refs/tags/$tag:refs/tags/$tag")).call())
    }

    fun executePush(req: PushRequest, log: Log): String {
        require(req.files.isNotEmpty()) { "No files selected" }
        require(req.branch.isNotBlank() && req.remote.isNotBlank()) { "Remote and branch are required" }
        // A dry run only checks access; it must not change the project.
        if (req.dryRun) {
            val exists = remoteRefs(req.url, req.token).any { it.name == "refs/heads/${req.branch}" }
            req.files.forEach { log(LogLevel.Info, "  $it") }
            return "Dry run: ${req.files.size} file(s) would go to ${req.branch} (${if (exists) "existing" else "new"} branch). Nothing changed."
        }
        if (!isRepo(req.dir)) init(req.dir)
        return open(req.dir) { git ->
            val repo = git.repository
            val headRef = "refs/heads/${req.branch}"
            if (repo.resolve("HEAD") == null) {
                // No commits yet (ZIP / plain folder): build on the remote history.
                setHead(git, headRef)
                val refs = remoteRefs(req.url, req.token)
                val base = refs.firstOrNull { it.name == headRef }
                    ?: refs.firstOrNull { r -> r.name.startsWith("refs/heads/") && r.objectId == refs.firstOrNull { it.name == "HEAD" }?.objectId }
                if (base != null) {
                    log(LogLevel.Command, "git fetch ${base.name}")
                    git.fetch().setRemote(req.url).setCredentialsProvider(creds(req.token))
                        .setRefSpecs(RefSpec("+${base.name}:refs/gitpush/base")).call()
                    repo.updateRef(headRef).apply { setNewObjectId(repo.resolve("refs/gitpush/base")); forceUpdate() }
                    git.reset().setMode(ResetCommand.ResetType.MIXED).call()
                }
            } else {
                checkoutBranch(git, req.branch)
                git.reset().setMode(ResetCommand.ResetType.MIXED).call()
            }
            setRemote(req.dir, req.remote, req.url)
            val (present, gone) = req.files.partition { File(req.dir, it).exists() }
            if (present.isNotEmpty()) git.add().apply { present.forEach { addFilepattern(it) } }.call()
            if (gone.isNotEmpty()) git.rm().setCached(true).apply { gone.forEach { addFilepattern(it) } }.call()
            val author = ensureIdentity(git, req.identity)
            val s = git.status().call()
            if (s.added.isNotEmpty() || s.changed.isNotEmpty() || s.removed.isNotEmpty() || req.amend) {
                val msg = listOf(req.message.ifBlank { "chore: update files" }, req.description.trim()).filter { it.isNotEmpty() }.joinToString("\n\n")
                val c = git.commit().setMessage(msg).setAuthor(author).setCommitter(author).setAmend(req.amend).call()
                log(LogLevel.Success, "Committed ${c.name.take(7)}")
            } else log(LogLevel.Warning, "No changes to commit; pushing existing commits")
            if (req.tag != null) git.tag().setName(req.tag).setForceUpdate(true).setAnnotated(false).call()
            push(git, req.remote, req.branch, req.mode, req.token, req.tag, log)
            "Pushed to ${req.remote}/${req.branch}"
        }
    }

    private fun writeChanges(git: Git, dir: File, changes: List<Change>) {
        for (c in changes) {
            val f = Scanner.safe(dir, c.path)
            require(f.parentFile!!.canonicalPath.startsWith(dir.canonicalPath)) { "Unsafe path: ${c.path}" }
            if (c.content == null) f.delete() else {
                f.parentFile?.mkdirs()
                f.writeBytes(c.content.toByteArray(Charsets.ISO_8859_1))
                if (c.executable) f.setExecutable(true)
            }
        }
    }

    private fun stage(git: Git, dir: File, changes: List<Change>) {
        val (present, gone) = changes.partition { it.content != null }
        if (present.isNotEmpty()) git.add().apply { present.forEach { addFilepattern(it.path) } }.call()
        if (gone.isNotEmpty()) git.rm().setCached(true).apply { gone.forEach { addFilepattern(it.path) } }.call()
    }

    private fun plan(git: Git, files: List<FilePatch>, opt: ApplyOptions, dir: File, overlay: Map<String, String?> = emptyMap()) =
        Patches.apply(files, opt, read = { p ->
            if (p in overlay) overlay[p] else Scanner.safe(dir, p).takeIf { it.isFile }?.readBytes()?.toString(Charsets.ISO_8859_1)
        }, blob = { abbrev ->
            runCatching { git.repository.resolve(abbrev)?.let { git.repository.open(it).bytes.toString(Charsets.ISO_8859_1) } }.getOrNull()
        })

    fun executePatch(req: PatchRequest, log: Log): String {
        require(req.patches.isNotEmpty()) { "No patch files loaded" }
        val dir: File
        if (req.remoteClone) {
            require(req.url.isNotBlank()) { "Select a repository first" }
            require(req.branch.isNotBlank()) { "Remote and branch are required" }
            dir = req.tempDir.apply { deleteRecursively() }
            val exists = remoteRefs(req.url, req.token).any { it.name == "refs/heads/${req.branch}" }
            clone(req.url, if (exists) req.branch else req.defaultBranch.ifBlank { "main" }, dir, req.token, log)
        } else {
            dir = requireNotNull(req.localDir) { "No local project loaded" }
            require(isRepo(dir)) { "Loaded project is not a git repository" }
        }
        try {
            return open(dir) { git ->
                if (!req.dryRun && !req.localOnly && req.branch.isNotBlank()) checkoutBranch(git, req.branch)
                val commits = req.useAm && !req.dryRun
                require(!(req.useAm && req.options.reverse)) { "Reverse is only supported with 'apply + commit'" }
                if (req.dryRun) {
                    val overlay = HashMap<String, String?>()
                    req.patches.flatMap { p -> p.mails.map { Patches.parseDiff(it.diff) } }.filter { it.isNotEmpty() }.forEach { files ->
                        plan(git, files, req.options, dir, overlay).forEach { overlay[it.path] = it.content }
                    }
                    return@open "Patch check passed: ${req.patches.size} file(s) apply cleanly. Nothing changed."
                }
                val me = ensureIdentity(git, req.identity)
                if (commits) {
                    val s = git.status().call()
                    require(!s.hasUncommittedChanges()) { "git am needs a clean working tree. Commit or stash first." }
                    val start = git.repository.resolve("HEAD")
                    try {
                        for (p in req.patches) for (m in p.mails) {
                            val changes = plan(git, Patches.parseDiff(m.diff), req.options, dir)
                            writeChanges(git, dir, changes); stage(git, dir, changes)
                            val author = authorOf(m, me)
                            val msg = listOf(utf8(m.subject ?: p.suggestedMessage()), utf8(m.body)).filter { it.isNotBlank() }.joinToString("\n\n")
                            git.commit().setMessage(msg).setAuthor(author).setCommitter(me).call()
                            log(LogLevel.Success, "Applied: ${msg.lineSequence().first()}")
                        }
                    } catch (e: Exception) {
                        if (start != null) git.reset().setMode(ResetCommand.ResetType.HARD).setRef(start.name).call()
                        throw e
                    }
                    if (req.localOnly) return@open "Applied patch(es) with am locally."
                } else {
                    val overlay = LinkedHashMap<String, Change>()
                    for (p in req.patches) for (m in p.mails) {
                        val files = Patches.parseDiff(m.diff)
                        if (files.isEmpty()) continue
                        plan(git, files, req.options, dir, overlay.mapValues { it.value.content }).forEach { overlay[it.path] = it }
                    }
                    val changes = overlay.values.toList()
                    require(changes.isNotEmpty()) { "Patch produced no changes" }
                    writeChanges(git, dir, changes)
                    if (req.localOnly) return@open "Applied ${changes.size} change(s) to the working tree (not committed)."
                    stage(git, dir, changes)
                    val msg = listOf(req.message.ifBlank { "fix: apply patch" }, req.description.trim()).filter { it.isNotEmpty() }.joinToString("\n\n")
                    git.commit().setMessage(msg).setAuthor(me).setCommitter(me).setAmend(req.amend).call()
                }
                if (req.tag != null) git.tag().setName(req.tag).setForceUpdate(true).setAnnotated(false).call()
                setRemote(dir, req.remote, req.url)
                push(git, req.remote, req.branch, req.mode, req.token, req.tag, log)
                "Applied ${req.patches.size} patch file(s) and pushed to ${req.remote}/${req.branch}"
            }
        } finally {
            if (req.remoteClone) dir.deleteRecursively()
        }
    }

    private fun authorOf(m: Mail, fallback: PersonIdent): PersonIdent {
        val raw = m.author?.let(::utf8) ?: return fallback
        val name = raw.substringBefore('<').trim().removeSurrounding("\"")
        val email = raw.substringAfter('<', "").substringBefore('>')
        val date = m.date?.let { runCatching { SimpleDateFormat("EEE, d MMM yyyy HH:mm:ss Z", Locale.US).parse(it) }.getOrNull() } ?: Date()
        return PersonIdent(PersonIdent(name, email), date)
    }

    fun fetch(dir: File, token: String, log: Log): String = open(dir) { git ->
        git.repository.remoteNames.forEach {
            log(LogLevel.Command, "git fetch --prune $it")
            git.fetch().setRemote(it).setRemoveDeletedRefs(true).setCredentialsProvider(creds(token)).call()
        }
        "Fetch complete"
    }

    fun pull(dir: File, remote: String, branch: String, token: String, log: Log): String = open(dir) { git ->
        log(LogLevel.Command, "git pull --rebase $remote $branch")
        val r = git.pull().setRemote(remote).setRemoteBranchName(branch).setRebase(true).setCredentialsProvider(creds(token)).call()
        if (!r.isSuccessful) {
            runCatching { git.rebase().setOperation(org.eclipse.jgit.api.RebaseCommand.Operation.ABORT).call() }
            error("Pull failed (${r.rebaseResult?.status}); rebase aborted")
        }
        "Pull complete"
    }

    fun stash(dir: File): String = open(dir) { git ->
        if (git.stashCreate().setIncludeUntracked(true).call() == null) "Nothing to stash" else "Stashed changes"
    }
    fun stashes(dir: File): List<String> = if (!isRepo(dir)) emptyList() else open(dir) { git ->
        git.stashList().call().mapIndexed { i, c -> "stash@{$i}  ${c.shortMessage}" }
    }
    fun applyStash(dir: File, index: Int, pop: Boolean): String = open(dir) { git ->
        git.stashApply().setStashRef("stash@{$index}").call()
        if (pop) git.stashDrop().setStashRef(index).call()
        "${if (pop) "Popped" else "Applied"} stash@{$index}"
    }
    fun dropStash(dir: File, index: Int): String = open(dir) { it.stashDrop().setStashRef(index).call(); "Dropped stash@{$index}" }

    fun branches(dir: File): List<Branch> = if (!isRepo(dir)) emptyList() else open(dir) { git ->
        val current = git.repository.fullBranch
        git.branchList().call().filter { it.name.startsWith(Constants.R_HEADS) }.map {
            val name = it.name.removePrefix(Constants.R_HEADS)
            val t = BranchTrackingStatus.of(git.repository, name)
            Branch(name, it.name == current, t?.remoteTrackingBranch?.removePrefix("refs/remotes/"), t?.aheadCount ?: 0, t?.behindCount ?: 0)
        }
    }
    fun createBranch(dir: File, name: String, checkout: Boolean): String = open(dir) { git ->
        git.branchCreate().setName(name.trim()).call()
        if (checkout) git.checkout().setName(name.trim()).call()
        "Created branch ${name.trim()}"
    }
    fun switchBranch(dir: File, name: String): String = open(dir) { it.checkout().setName(name.trim()).call(); "Switched to ${name.trim()}" }
    fun renameBranch(dir: File, old: String, new: String): String = open(dir) {
        it.branchRename().setOldName(old).setNewName(new.trim()).call(); "Renamed $old to ${new.trim()}"
    }
    fun deleteBranch(dir: File, name: String, force: Boolean): String = open(dir) {
        it.branchDelete().setBranchNames("refs/heads/$name").setForce(force).call(); "Deleted branch $name"
    }

    fun cherryPick(dir: File, sha: String, identity: Identity): String = open(dir) { git ->
        ensureIdentity(git, identity)
        val r = git.cherryPick().include(parse(git, sha)).call()
        check(r.status == CherryPickResult.CherryPickStatus.OK) { "Cherry-pick ${r.status}; resolve in the editor or reset" }
        "Cherry-picked ${sha.take(7)}"
    }
    fun revert(dir: File, sha: String, identity: Identity): String = open(dir) { git ->
        ensureIdentity(git, identity)
        checkNotNull(git.revert().include(parse(git, sha)).call()) { "Revert failed (conflicts)" }
        "Reverted ${sha.take(7)}"
    }
}
