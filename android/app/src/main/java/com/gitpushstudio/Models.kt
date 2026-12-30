package com.gitpushstudio

enum class PushMode(val label: String) { Direct("Direct"), BranchPr("Branch + PR"), Lease("Force (lease)"), Force("Force") }
enum class FileFilter(val label: String) { All("All"), Changed("Changed"), Selected("Selected"), Warnings("Warn") }
enum class FileStatus(val badge: String) { Added("A"), Modified("M"), Deleted("D"), Untracked("U"), Ignored("I"), Unchanged(" ") }
enum class LogLevel { Info, Command, Success, Warning, Error }

data class LogEntry(val level: LogLevel, val message: String, val time: Long = System.currentTimeMillis())
data class Account(val id: String, val username: String, val scopes: String)
data class Profile(val name: String, val remote: String, val branch: String, val mode: PushMode, val ignore: List<String> = DEFAULT_IGNORE)
val DEFAULT_IGNORE = listOf(".env", "node_modules/", "target/", "dist/", ".DS_Store")

data class FileEntry(
    val path: String, val size: Long, val status: FileStatus, val selected: Boolean,
    val secret: String? = null, val large: Boolean = false,
)
data class Commit(val sha: String, val author: String, val email: String, val date: String, val subject: String) {
    val short get() = sha.take(7)
}
data class CommitDetail(val sha: String, val body: String, val files: List<Pair<String, String>>, val diff: String)
data class Branch(val name: String, val current: Boolean, val upstream: String?, val ahead: Int, val behind: Int)
data class Repo(val fullName: String, val defaultBranch: String, val private: Boolean, val cloneUrl: String, val htmlUrl: String, val description: String)
data class RepoSettings(
    val fullName: String, val description: String, val homepage: String, val private: Boolean, val defaultBranch: String,
    val topics: List<String>, val issues: Boolean, val wiki: Boolean, val projects: Boolean,
)
data class Run(val id: Long, val name: String, val status: String, val conclusion: String?, val branch: String, val url: String, val updated: String)
data class TreeEntry(val path: String, val sha: String, val size: Long, val dir: Boolean)
data class EditorTab(val path: String, val remote: Boolean, val sha: String?, val content: String, val saved: String) {
    val dirty get() = content != saved
    val id get() = (if (remote) "remote:" else "local:") + path
}
