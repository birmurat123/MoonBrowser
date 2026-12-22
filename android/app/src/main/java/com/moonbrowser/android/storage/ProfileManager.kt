package com.moonbrowser.android.storage

import com.google.gson.Gson
import com.google.gson.GsonBuilder
import com.google.gson.annotations.SerializedName
import java.io.File
import java.util.UUID

data class BrowserProfile(
    @SerializedName("id") val id: String = ProfileManager.DEFAULT_ID,
    @SerializedName("name") val name: String = ProfileManager.DEFAULT_NAME,
    @SerializedName("createdAtEpochSec") val createdAtEpochSec: Long = 0L
)

data class ProfileRegistryState(
    @SerializedName("activeProfileId") val activeProfileId: String = ProfileManager.DEFAULT_ID,
    @SerializedName("profiles") val profiles: List<BrowserProfile> = listOf(BrowserProfile())
)

/**
 * Lightweight multi-profile storage namespace manager.
 * When multiProfilesEnabled is OFF, only the default profile ("default" -> filesDir/browser_state.json)
 * is used with zero extra overhead or disk writes.
 */
class ProfileManager(private val filesDir: File) {
    private val gson: Gson = GsonBuilder().setPrettyPrinting().create()
    private val registryFile = File(filesDir, "profiles_index.json")
    private val profilesRoot = File(filesDir, "profiles")
    private val lock = Any()

    private var state: ProfileRegistryState = loadRegistry()

    private fun loadRegistry(): ProfileRegistryState {
        if (!registryFile.isFile) return defaultRegistry()
        return try {
            val parsed = gson.fromJson(registryFile.readText(), ProfileRegistryState::class.java)
                ?: return defaultRegistry()
            val cleaned = sanitizeProfiles(parsed.profiles)
            val active = if (cleaned.any { it.id == parsed.activeProfileId }) parsed.activeProfileId else DEFAULT_ID
            ProfileRegistryState(activeProfileId = active, profiles = cleaned)
        } catch (_: Exception) {
            defaultRegistry()
        }
    }

    private fun saveRegistry() {
        try {
            if (!filesDir.exists()) filesDir.mkdirs()
            val tmp = File(filesDir, "profiles_index.json.tmp")
            tmp.writeText(gson.toJson(state))
            java.nio.file.Files.move(
                tmp.toPath(),
                registryFile.toPath(),
                java.nio.file.StandardCopyOption.REPLACE_EXISTING
            )
        } catch (_: Exception) {
            // ignore disk errors
        }
    }

    fun list(): List<BrowserProfile> = synchronized(lock) { state.profiles.toList() }

    fun activeProfileId(): String = synchronized(lock) { state.activeProfileId }

    fun stateFileFor(profileId: String): File {
        val safe = sanitizeProfileId(profileId)
        if (safe == DEFAULT_ID) return File(filesDir, "browser_state.json")
        return File(File(profilesRoot, safe), "browser_state.json")
    }

    fun createProfile(rawName: String): BrowserProfile = synchronized(lock) {
        val cleanName = rawName.trim().take(32).ifBlank { "Profile ${state.profiles.size + 1}" }
        val id = "prof-" + UUID.randomUUID().toString().take(8)
        val profile = BrowserProfile(
            id = id,
            name = cleanName,
            createdAtEpochSec = System.currentTimeMillis() / 1000L
        )
        state = state.copy(profiles = state.profiles + profile)
        saveRegistry()
        profile
    }

    fun setActiveProfile(profileId: String): String = synchronized(lock) {
        val target = if (state.profiles.any { it.id == profileId }) profileId else DEFAULT_ID
        if (state.activeProfileId != target) {
            state = state.copy(activeProfileId = target)
            saveRegistry()
        }
        target
    }

    fun renameProfile(profileId: String, newName: String): List<BrowserProfile> = synchronized(lock) {
        val clean = newName.trim().take(32)
        if (clean.isEmpty()) return@synchronized state.profiles.toList()
        state = state.copy(
            profiles = state.profiles.map { if (it.id == profileId) it.copy(name = clean) else it }
        )
        saveRegistry()
        state.profiles.toList()
    }

    fun deleteProfile(profileId: String): Pair<String, List<BrowserProfile>> = synchronized(lock) {
        if (profileId == DEFAULT_ID) return@synchronized (state.activeProfileId to state.profiles.toList())
        val remaining = state.profiles.filterNot { it.id == profileId }
        val nextActive = if (state.activeProfileId == profileId) DEFAULT_ID else state.activeProfileId
        state = ProfileRegistryState(activeProfileId = nextActive, profiles = sanitizeProfiles(remaining))
        saveRegistry()
        val safe = sanitizeProfileId(profileId)
        if (safe != DEFAULT_ID) {
            runCatching { File(profilesRoot, safe).deleteRecursively() }
        }
        nextActive to state.profiles.toList()
    }

    companion object {
        const val DEFAULT_ID = "default"
        const val DEFAULT_NAME = "Default"

        private fun defaultRegistry() = ProfileRegistryState(
            activeProfileId = DEFAULT_ID,
            profiles = listOf(BrowserProfile(DEFAULT_ID, DEFAULT_NAME, 0L))
        )

        fun sanitizeProfileId(id: String?): String {
            val raw = id?.trim().orEmpty()
            if (raw.isEmpty() || raw == DEFAULT_ID) return DEFAULT_ID
            val safe = raw.replace(Regex("[^A-Za-z0-9_-]"), "")
            return if (safe.isEmpty() || safe.length > 48) DEFAULT_ID else safe
        }

        @Suppress("SENSELESS_COMPARISON", "UNCHECKED_CAST")
        private fun sanitizeProfiles(list: List<BrowserProfile>?): List<BrowserProfile> {
            val raw = (list as List<Any?>?) ?: emptyList()
            val out = ArrayList<BrowserProfile>()
            val seen = HashSet<String>()
            for (item in raw) {
                val p = item as? BrowserProfile ?: continue
                val id = sanitizeProfileId(p.id as String?)
                val name = ((p.name as String?) ?: "").trim().ifBlank { if (id == DEFAULT_ID) DEFAULT_NAME else id }
                if (seen.add(id)) out.add(BrowserProfile(id = id, name = name, createdAtEpochSec = p.createdAtEpochSec))
            }
            if (out.none { it.id == DEFAULT_ID }) {
                out.add(0, BrowserProfile(DEFAULT_ID, DEFAULT_NAME, 0L))
            }
            return out
        }
    }
}
