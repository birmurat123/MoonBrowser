package com.moonbrowser.android.web

import java.net.URI

/** Per-site choice shown in the Site Controls sheet. */
enum class SiteChoice { DEFAULT, ALLOW, BLOCK }

/** Immutable snapshot of the per-site control lists. */
data class SiteControlRules(
    val enabled: Boolean = false,
    val blockNotificationsByDefault: Boolean = false,
    val jsDisabledDomains: Set<String> = emptySet(),
    val autoplayBlockedDomains: Set<String> = emptySet(),
    val autoplayAllowedDomains: Set<String> = emptySet(),
    val notificationsAllowedDomains: Set<String> = emptySet(),
    val notificationsBlockedDomains: Set<String> = emptySet(),
)

/**
 * Pure resolution rules for the opt-in per-site controls (JavaScript, autoplay, notifications).
 * While the feature is OFF every query returns the pre-existing global behaviour.
 */
object SiteControls {

    /** Lower-cased host of an http(s) URL, or "" for anything else. */
    fun hostOf(url: String?): String {
        if (url.isNullOrBlank()) return ""
        val lower = url.trim().lowercase()
        if (!lower.startsWith("http://") && !lower.startsWith("https://")) return ""
        return try {
            URI(url.trim()).host?.lowercase()?.trim('.') ?: ""
        } catch (_: Exception) {
            ""
        }
    }

    /** Exact host or a parent domain match ("a.example.com" matches "example.com"). */
    private fun matches(host: String, domains: Set<String>): Boolean {
        if (host.isEmpty() || domains.isEmpty()) return false
        return domains.any { d ->
            val dd = d.lowercase().trim('.')
            dd.isNotEmpty() && (host == dd || host.endsWith(".$dd"))
        }
    }

    fun jsEnabled(host: String, rules: SiteControlRules): Boolean =
        !(rules.enabled && matches(host, rules.jsDisabledDomains))

    /**
     * Whether media needs a user gesture. Per-site block wins, then per-site allow,
     * otherwise the global autoplay-sound setting.
     */
    fun autoplayRequiresGesture(host: String, globalBlocked: Boolean, rules: SiteControlRules): Boolean {
        if (!rules.enabled) return globalBlocked
        if (matches(host, rules.autoplayBlockedDomains)) return true
        if (matches(host, rules.autoplayAllowedDomains)) return false
        return globalBlocked
    }

    /** Per-site block wins, then per-site allow, otherwise the default-block toggle. */
    fun notificationsAllowed(host: String, rules: SiteControlRules): Boolean {
        if (!rules.enabled) return true
        if (matches(host, rules.notificationsBlockedDomains)) return false
        if (matches(host, rules.notificationsAllowedDomains)) return true
        return !rules.blockNotificationsByDefault
    }

    fun jsChoice(host: String, rules: SiteControlRules): SiteChoice =
        if (matches(host, rules.jsDisabledDomains)) SiteChoice.BLOCK else SiteChoice.DEFAULT

    fun autoplayChoice(host: String, rules: SiteControlRules): SiteChoice = when {
        matches(host, rules.autoplayBlockedDomains) -> SiteChoice.BLOCK
        matches(host, rules.autoplayAllowedDomains) -> SiteChoice.ALLOW
        else -> SiteChoice.DEFAULT
    }

    fun notificationsChoice(host: String, rules: SiteControlRules): SiteChoice = when {
        matches(host, rules.notificationsBlockedDomains) -> SiteChoice.BLOCK
        matches(host, rules.notificationsAllowedDomains) -> SiteChoice.ALLOW
        else -> SiteChoice.DEFAULT
    }

    private fun Set<String>.without(host: String): Set<String> = filterNot { it.equals(host, true) }.toSet()
    private fun Set<String>.with(host: String): Set<String> = without(host) + host

    fun withJs(rules: SiteControlRules, host: String, choice: SiteChoice): SiteControlRules =
        if (host.isEmpty()) rules else rules.copy(
            jsDisabledDomains = if (choice == SiteChoice.BLOCK) rules.jsDisabledDomains.with(host) else rules.jsDisabledDomains.without(host)
        )

    fun withAutoplay(rules: SiteControlRules, host: String, choice: SiteChoice): SiteControlRules =
        if (host.isEmpty()) rules else rules.copy(
            autoplayBlockedDomains = if (choice == SiteChoice.BLOCK) rules.autoplayBlockedDomains.with(host) else rules.autoplayBlockedDomains.without(host),
            autoplayAllowedDomains = if (choice == SiteChoice.ALLOW) rules.autoplayAllowedDomains.with(host) else rules.autoplayAllowedDomains.without(host)
        )

    fun withNotifications(rules: SiteControlRules, host: String, choice: SiteChoice): SiteControlRules =
        if (host.isEmpty()) rules else rules.copy(
            notificationsAllowedDomains = if (choice == SiteChoice.ALLOW) rules.notificationsAllowedDomains.with(host) else rules.notificationsAllowedDomains.without(host),
            notificationsBlockedDomains = if (choice == SiteChoice.BLOCK) rules.notificationsBlockedDomains.with(host) else rules.notificationsBlockedDomains.without(host)
        )

    /** Clears every per-site override for [host]. */
    fun resetHost(rules: SiteControlRules, host: String): SiteControlRules =
        withNotifications(withAutoplay(withJs(rules, host, SiteChoice.DEFAULT), host, SiteChoice.DEFAULT), host, SiteChoice.DEFAULT)

    /** Null-safe clean-up of a persisted domain set (null / non-string entries dropped). */
    @Suppress("UNCHECKED_CAST")
    fun sanitizeDomains(set: Set<String>?): Set<String> {
        val raw = (set as Set<Any?>?) ?: return emptySet()
        return raw.filterIsInstance<String>().map { it.trim().lowercase() }.filter { it.isNotEmpty() && it.length <= 253 }.toSet()
    }

    /**
     * Makes the page's Notification permission read "denied" for sites that are blocked.
     * Only injected when per-site controls are ON and the site resolves to blocked.
     */
    const val DENY_NOTIFICATIONS_JS = """
(function(){
  try {
    if (!('Notification' in window)) return;
    var N = window.Notification;
    var Denied = function(){ throw new TypeError('Notifications are blocked for this site'); };
    Denied.requestPermission = function(cb){ if (typeof cb === 'function') { try { cb('denied'); } catch(e){} } return Promise.resolve('denied'); };
    try { Object.defineProperty(Denied, 'permission', { get: function(){ return 'denied'; } }); } catch(e) {}
    Denied.prototype = N.prototype;
    window.Notification = Denied;
  } catch(e) {}
})();
"""
}
