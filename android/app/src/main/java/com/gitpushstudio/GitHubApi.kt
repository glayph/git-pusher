package com.gitpushstudio

import okhttp3.HttpUrl.Companion.toHttpUrl
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import org.json.JSONArray
import org.json.JSONObject
import java.util.Base64

class GitHubApi(private val token: String) {
    private companion object { val client = OkHttpClient(); val JSON = "application/json".toMediaType() }

    private fun url(path: String, vararg query: Pair<String, String>) = "https://api.github.com".toHttpUrl().newBuilder()
        .apply { path.split('/').filter { it.isNotEmpty() }.forEach { addPathSegment(it) }; query.forEach { addQueryParameter(it.first, it.second) } }.build()

    private fun send(method: String, url: okhttp3.HttpUrl, body: JSONObject? = null): Pair<String, String?> {
        val payload = body?.toString()?.toRequestBody(JSON) ?: if (method == "POST") "".toRequestBody() else null
        val req = Request.Builder().url(url).method(method, payload)
            .header("Authorization", "Bearer ${token.trim()}").header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28").header("User-Agent", "GitPush-Studio-Android").build()
        client.newCall(req).execute().use {
            val text = it.body?.string().orEmpty()
            check(it.isSuccessful) { "GitHub ${it.code}: ${runCatching { JSONObject(text).getString("message") }.getOrDefault(text.take(200))}" }
            return text to it.header("x-oauth-scopes")
        }
    }
    private fun obj(method: String, url: okhttp3.HttpUrl, body: JSONObject? = null) = JSONObject(send(method, url, body).first)
    private fun JSONArray.objects() = (0 until length()).map { getJSONObject(it) }
    private fun JSONObject.str(k: String) = if (isNull(k)) "" else optString(k)

    fun verify(): Pair<String, String> {
        val (text, scopes) = send("GET", url("user"))
        return JSONObject(text).getString("login") to (scopes ?: "fine-grained")
    }
    private fun repo(o: JSONObject) = Repo(o.getString("full_name"), o.str("default_branch").ifEmpty { "main" }, o.optBoolean("private"),
        o.getString("clone_url"), o.str("html_url"), o.str("description"))

    fun repos(): List<Repo> {
        val out = mutableListOf<Repo>()
        for (page in 1..20) {
            val a = JSONArray(send("GET", url("user/repos", "per_page" to "100", "sort" to "updated", "page" to "$page")).first)
            out += a.objects().map(::repo)
            if (a.length() < 100) break
        }
        return out
    }
    fun createRepo(name: String, description: String, private: Boolean) = repo(obj("POST", url("user/repos"),
        JSONObject().put("name", name.trim()).put("description", description.trim()).put("private", private).put("auto_init", false)))
    fun branches(full: String): List<String> =
        JSONArray(send("GET", url("repos/$full/branches", "per_page" to "100")).first).objects().map { it.getString("name") }
    fun createPr(full: String, title: String, head: String, base: String, body: String) = obj("POST", url("repos/$full/pulls"),
        JSONObject().put("title", title).put("head", head).put("base", base).put("body", body)).getString("html_url")
    fun createRelease(full: String, tag: String, name: String, notes: String) = obj("POST", url("repos/$full/releases"),
        JSONObject().put("tag_name", tag.trim()).put("name", name.trim()).put("body", notes.trim())).getString("html_url")

    fun tree(full: String, ref: String): List<TreeEntry> {
        val o = JSONObject(send("GET", "https://api.github.com/repos/$full".toHttpUrl().newBuilder()
            .addPathSegment("git").addPathSegment("trees").addPathSegment(ref).addQueryParameter("recursive", "1").build()).first)
        return o.getJSONArray("tree").objects().filter { it.str("type") in listOf("blob", "tree") }
            .map { TreeEntry(it.getString("path"), it.str("sha"), it.optLong("size"), it.str("type") == "tree") }.sortedBy { it.path }
    }
    fun file(full: String, path: String, ref: String): Pair<String, String> {
        val o = obj("GET", url("repos/$full/contents/$path", "ref" to ref))
        val bytes = Base64.getMimeDecoder().decode(o.getString("content"))
        val text = Charsets.UTF_8.newDecoder().decode(java.nio.ByteBuffer.wrap(bytes)).toString() // rejects binary
        return text to o.getString("sha")
    }
    fun putFile(full: String, path: String, content: String, message: String, branch: String, sha: String?): String {
        val body = JSONObject().put("message", message).put("branch", branch).put("content", Base64.getEncoder().encodeToString(content.toByteArray()))
        if (!sha.isNullOrEmpty()) body.put("sha", sha)
        return obj("PUT", url("repos/$full/contents/$path"), body).getJSONObject("content").getString("sha")
    }
    fun deleteFile(full: String, path: String, message: String, branch: String, sha: String) {
        send("DELETE", url("repos/$full/contents/$path"), JSONObject().put("message", message).put("branch", branch).put("sha", sha))
    }

    private fun settings(o: JSONObject) = RepoSettings(o.getString("full_name"), o.str("description"), o.str("homepage"), o.optBoolean("private"),
        o.str("default_branch"), o.optJSONArray("topics")?.let { a -> (0 until a.length()).map { a.getString(it) } }.orEmpty(),
        o.optBoolean("has_issues"), o.optBoolean("has_wiki"), o.optBoolean("has_projects"))
    fun settings(full: String) = settings(obj("GET", url("repos/$full")))
    fun update(s: RepoSettings): RepoSettings {
        val updated = settings(obj("PATCH", url("repos/${s.fullName}"), JSONObject().put("description", s.description).put("homepage", s.homepage)
            .put("private", s.private).put("default_branch", s.defaultBranch).put("has_issues", s.issues).put("has_wiki", s.wiki).put("has_projects", s.projects)))
        send("PUT", url("repos/${s.fullName}/topics"), JSONObject().put("names", JSONArray(s.topics)))
        return updated.copy(topics = s.topics)
    }
    fun runs(full: String): List<Run> = obj("GET", url("repos/$full/actions/runs", "per_page" to "15")).getJSONArray("workflow_runs").objects().map {
        Run(it.getLong("id"), it.str("name"), it.str("status"), it.str("conclusion").ifEmpty { null }, it.str("head_branch"), it.str("html_url"), it.str("updated_at"))
    }
    fun rerun(full: String, id: Long) { send("POST", url("repos/$full/actions/runs/$id/rerun")) }
}
