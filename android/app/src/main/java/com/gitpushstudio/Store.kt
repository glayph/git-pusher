package com.gitpushstudio

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import org.json.JSONArray
import org.json.JSONObject
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

data class Config(
    val accounts: List<Account> = emptyList(), val active: String? = null,
    val authorName: String = "", val authorEmail: String = "", val defaultBranch: String = "main",
    val flattenZip: Boolean = true, val scanSecrets: Boolean = true, val dark: Boolean = true,
    val profiles: List<Profile> = listOf(Profile("main", "origin", "main", PushMode.Direct)), val profile: Int = 0,
    val recentProjects: List<String> = emptyList(), val recentRepos: List<String> = emptyList(), val history: List<String> = emptyList(),
)

class Store(context: Context) {
    private val prefs = context.getSharedPreferences("gitpush", Context.MODE_PRIVATE)
    private fun strings(a: JSONArray?) = a?.let { (0 until it.length()).map { i -> it.getString(i) } }.orEmpty()
    private fun objects(a: JSONArray?) = a?.let { (0 until it.length()).map { i -> it.getJSONObject(i) } }.orEmpty()

    fun load(): Config = runCatching {
        val o = JSONObject(prefs.getString("config", null) ?: return Config())
        val d = Config()
        Config(
            objects(o.optJSONArray("accounts")).map { Account(it.getString("id"), it.getString("user"), it.optString("scopes")) },
            o.optString("active").ifEmpty { null }, o.optString("name"), o.optString("email"), o.optString("branch", "main"),
            o.optBoolean("flatten", true), o.optBoolean("secrets", true), o.optBoolean("dark", true),
            objects(o.optJSONArray("profiles")).map {
                Profile(it.getString("name"), it.getString("remote"), it.getString("branch"), PushMode.valueOf(it.getString("mode")), strings(it.optJSONArray("ignore")))
            }.ifEmpty { d.profiles },
            o.optInt("profile"), strings(o.optJSONArray("projects")), strings(o.optJSONArray("repos")), strings(o.optJSONArray("history")),
        )
    }.getOrDefault(Config())

    fun save(c: Config) {
        val o = JSONObject().put("active", c.active ?: "").put("name", c.authorName).put("email", c.authorEmail).put("branch", c.defaultBranch)
            .put("flatten", c.flattenZip).put("secrets", c.scanSecrets).put("dark", c.dark).put("profile", c.profile)
            .put("projects", JSONArray(c.recentProjects)).put("repos", JSONArray(c.recentRepos)).put("history", JSONArray(c.history))
            .put("accounts", JSONArray(c.accounts.map { JSONObject().put("id", it.id).put("user", it.username).put("scopes", it.scopes) }))
            .put("profiles", JSONArray(c.profiles.map {
                JSONObject().put("name", it.name).put("remote", it.remote).put("branch", it.branch).put("mode", it.mode.name).put("ignore", JSONArray(it.ignore))
            }))
        prefs.edit().putString("config", o.toString()).apply()
    }

    // Tokens are encrypted with a key that never leaves the Android Keystore.
    private fun key(): SecretKey {
        val ks = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        (ks.getKey("gitpush_token", null) as SecretKey?)?.let { return it }
        return KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore").apply {
            init(KeyGenParameterSpec.Builder("gitpush_token", KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM).setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE).build())
        }.generateKey()
    }
    fun storeToken(id: String, token: String) {
        val c = Cipher.getInstance("AES/GCM/NoPadding").apply { init(Cipher.ENCRYPT_MODE, key()) }
        val data = c.iv + c.doFinal(token.toByteArray())
        prefs.edit().putString("token_$id", Base64.encodeToString(data, Base64.NO_WRAP)).apply()
    }
    fun token(id: String): String? = runCatching {
        val data = Base64.decode(prefs.getString("token_$id", null) ?: return null, Base64.NO_WRAP)
        val c = Cipher.getInstance("AES/GCM/NoPadding").apply { init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(128, data, 0, 12)) }
        String(c.doFinal(data, 12, data.size - 12))
    }.getOrNull()
    fun deleteToken(id: String) { prefs.edit().remove("token_$id").apply() }
}
