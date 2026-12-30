package com.gitpushstudio

import org.eclipse.jgit.api.Git
import org.eclipse.jgit.api.ResetCommand
import org.eclipse.jgit.transport.URIish
import java.io.File

/** A git command line backed by JGit (Android ships no git binary). */
object Terminal {
    val QUICK = listOf("status", "branch -a", "log -n 5 --oneline", "diff --stat")
    const val HELP = "Supported: init status log diff show add rm commit push pull fetch branch checkout switch stash tag remote reset merge cherry-pick revert"

    fun split(input: String): List<String> {
        val out = mutableListOf<String>(); val cur = StringBuilder()
        var quote: Char? = null; var has = false; var i = 0
        while (i < input.length) {
            val c = input[i]
            when {
                quote != null && c == quote -> quote = null
                c == '\\' && quote != '\'' && i + 1 < input.length -> { cur.append(input[++i]); has = true }
                quote != null -> cur.append(c)
                c == '"' || c == '\'' -> { quote = c; has = true }
                c.isWhitespace() -> if (has) { out += cur.toString(); cur.clear(); has = false }
                else -> { cur.append(c); has = true }
            }
            i++
        }
        if (has) out += cur.toString()
        return out
    }

    fun run(dir: File, command: String, token: String, identity: Identity, log: Log): String {
        val args = split(command.trim().removePrefix("git "))
        require(args.isNotEmpty()) { "Empty git command" }
        val cmd = args[0]
        val rest = args.drop(1)
        val flags = rest.filter { it.startsWith("-") }
        val words = rest.filter { !it.startsWith("-") }
        if (cmd == "init") { GitEngine.init(dir); return "Initialized repository" }
        if (cmd == "help") return HELP
        require(GitEngine.isRepo(dir)) { "Not a git repository (run: init)" }
        fun need(n: Int) = require(words.size >= n) { "Missing argument for '$cmd'" }
        val branch = GitEngine.currentBranch(dir).orEmpty()
        return Git.open(dir).use { git ->
            when (cmd) {
                "status" -> GitEngine.status(dir).filterValues { it != FileStatus.Ignored }.entries.sortedBy { it.key }
                    .joinToString("\n") { "${it.value.badge} ${it.key}" }.ifEmpty { "nothing to commit, working tree clean" }.let { "On branch $branch\n$it" }
                "log" -> {
                    val n = rest.indexOf("-n").takeIf { it >= 0 }?.let { rest.getOrNull(it + 1)?.toIntOrNull() } ?: 20
                    GitEngine.commits(dir, n).joinToString("\n") {
                        if ("--oneline" in flags) "${it.short} ${it.subject}" else "commit ${it.sha}\nAuthor: ${it.author} <${it.email}>\nDate: ${it.date}\n\n    ${it.subject}\n"
                    }
                }
                "diff" -> {
                    val d = GitEngine.diff(dir, words.firstOrNull())
                    if ("--stat" in flags) Patches.parseDiff(d).joinToString("\n") { "${it.path.removePrefix("b/")} | +${it.additions} -${it.deletions}" } else d
                }
                "show" -> GitEngine.detail(dir, words.firstOrNull() ?: "HEAD").let { "${it.sha}\n${it.body}\n\n${it.diff}" }
                "add" -> {
                    require(words.isNotEmpty() || "-A" in flags) { "Nothing specified" }
                    val paths = words.ifEmpty { listOf(".") }
                    git.add().apply { paths.forEach { addFilepattern(it) } }.call()
                    git.add().setUpdate(true).apply { paths.forEach { addFilepattern(it) } }.call(); ""
                }
                "rm" -> { need(1); git.rm().setCached("--cached" in flags).apply { words.forEach { addFilepattern(it) } }.call(); "" }
                "commit" -> {
                    val m = rest.indexOf("-m").takeIf { it >= 0 }?.let { rest.getOrNull(it + 1) }
                    requireNotNull(m) { "Use: commit -m \"message\"" }
                    val c = git.commit().setMessage(m).setAmend("--amend" in flags)
                    if (identity.name.isNotBlank() && identity.email.isNotBlank()) c.setAuthor(identity.name, identity.email).setCommitter(identity.name, identity.email)
                    "[$branch ${c.call().name.take(7)}] $m"
                }
                "push" -> {
                    val mode = when { "--force-with-lease" in flags -> PushMode.Lease; "-f" in flags || "--force" in flags -> PushMode.Force; else -> PushMode.Direct }
                    GitEngine.push(git, words.getOrElse(0) { "origin" }, words.getOrElse(1) { branch }, mode, token, null, log); "Pushed"
                }
                "pull" -> GitEngine.pull(dir, words.getOrElse(0) { "origin" }, words.getOrElse(1) { branch }, token, log)
                "fetch" -> GitEngine.fetch(dir, token, log)
                "branch" -> when {
                    "-d" in flags || "-D" in flags -> { need(1); GitEngine.deleteBranch(dir, words[0], "-D" in flags) }
                    "-m" in flags -> { need(1); GitEngine.renameBranch(dir, if (words.size > 1) words[0] else branch, words.last()) }
                    words.isNotEmpty() -> GitEngine.createBranch(dir, words[0], false)
                    else -> git.branchList().apply { if ("-a" in flags) setListMode(org.eclipse.jgit.api.ListBranchCommand.ListMode.ALL) }.call()
                        .joinToString("\n") { (if (it.name == "refs/heads/$branch") "* " else "  ") + it.name.removePrefix("refs/heads/").removePrefix("refs/") }
                }
                "checkout", "switch" -> {
                    need(1)
                    if ("-b" in flags || "-c" in flags) GitEngine.createBranch(dir, words[0], true) else GitEngine.switchBranch(dir, words[0])
                }
                "stash" -> {
                    val index = words.getOrNull(1)?.filter { it.isDigit() }?.toIntOrNull() ?: 0
                    when (words.firstOrNull() ?: "push") {
                        "push" -> GitEngine.stash(dir)
                        "pop" -> GitEngine.applyStash(dir, index, true)
                        "apply" -> GitEngine.applyStash(dir, index, false)
                        "drop" -> GitEngine.dropStash(dir, index)
                        "list" -> GitEngine.stashes(dir).joinToString("\n")
                        else -> error("Unknown stash command")
                    }
                }
                "tag" -> when {
                    "-d" in flags -> { need(1); git.tagDelete().setTags(words[0]).call(); "Deleted tag ${words[0]}" }
                    words.isNotEmpty() -> { git.tag().setName(words[0]).setAnnotated(false).call(); "Tagged ${words[0]}" }
                    else -> git.tagList().call().joinToString("\n") { it.name.removePrefix("refs/tags/") }
                }
                "remote" -> when (words.firstOrNull()) {
                    "add", "set-url" -> { need(3); GitEngine.setRemote(dir, words[1], words[2]); "" }
                    "remove" -> { need(2); git.remoteRemove().setRemoteName(words[1]).call(); "" }
                    else -> git.remoteList().call().joinToString("\n") { r -> "${r.name}\t${r.urIs.joinToString { u: URIish -> u.toString() }}" }
                }
                "reset" -> {
                    val type = when { "--hard" in flags -> ResetCommand.ResetType.HARD; "--soft" in flags -> ResetCommand.ResetType.SOFT; else -> ResetCommand.ResetType.MIXED }
                    git.reset().setMode(type).setRef(words.firstOrNull() ?: "HEAD").call(); ""
                }
                "merge" -> {
                    need(1)
                    val id = requireNotNull(git.repository.resolve(words[0])) { "Unknown revision" }
                    "Merge: ${git.merge().include(id).call().mergeStatus}"
                }
                "cherry-pick" -> { need(1); GitEngine.cherryPick(dir, words[0], identity) }
                "revert" -> { need(1); GitEngine.revert(dir, words[0], identity) }
                else -> error("Unsupported command '$cmd'. $HELP")
            }
        }
    }
}
