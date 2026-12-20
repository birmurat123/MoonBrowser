package com.moonbrowser.android

import android.app.PictureInPictureParams
import android.app.role.RoleManager
import android.content.Intent
import android.os.Bundle
import android.provider.Settings
import android.util.Rational
import android.view.WindowManager
import android.widget.Toast
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.viewModels
import androidx.biometric.BiometricManager
import androidx.biometric.BiometricPrompt
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.core.content.ContextCompat
import androidx.core.content.FileProvider
import androidx.fragment.app.FragmentActivity
import com.moonbrowser.android.storage.LocalWifiSync
import com.moonbrowser.android.ui.BrowserScreen
import com.moonbrowser.android.ui.theme.MoonBrowserTheme
import com.moonbrowser.android.viewmodel.BrowserViewModel
import com.moonbrowser.android.web.TabWebViewPool
import java.io.File

class MainActivity : FragmentActivity() {

    private val vm: BrowserViewModel by viewModels()
    private var pendingExportPassword: String? = null
    private var pendingImportPassword: String? = null
    private var pendingQrPhotoFile: File? = null

    private val captureQrPhotoLauncher = registerForActivityResult(
        ActivityResultContracts.TakePicture()
    ) { ok ->
        val file = pendingQrPhotoFile
        pendingQrPhotoFile = null
        if (!ok || file == null) {
            try { file?.delete() } catch (_: Exception) {}
            return@registerForActivityResult
        }
        val decoded = LocalWifiSync.decodeQrFromPhotoFile(file)
        if (!decoded.isNullOrBlank()) {
            vm.setPendingSyncCode(decoded)
            Toast.makeText(this, "Pairing QR scanned!", Toast.LENGTH_SHORT).show()
        } else {
            Toast.makeText(this, "No QR code detected — try moving closer or paste the code.", Toast.LENGTH_LONG).show()
        }
    }

    private val createExportLauncher = registerForActivityResult(
        ActivityResultContracts.CreateDocument("application/octet-stream")
    ) { uri ->
        val pw = pendingExportPassword
        pendingExportPassword = null
        if (uri == null || pw == null) return@registerForActivityResult
        vm.exportVaultJson(pw) { res ->
            res.onSuccess { json ->
                try {
                    contentResolver.openOutputStream(uri)?.use { it.write(json.toByteArray(Charsets.UTF_8)) }
                    Toast.makeText(this, "Encrypted vault exported", Toast.LENGTH_SHORT).show()
                } catch (e: Exception) {
                    Toast.makeText(this, "Write error: ${e.message}", Toast.LENGTH_LONG).show()
                }
            }.onFailure {
                Toast.makeText(this, it.message ?: "Export failed", Toast.LENGTH_LONG).show()
            }
        }
    }

    private val openImportLauncher = registerForActivityResult(
        ActivityResultContracts.OpenDocument()
    ) { uri ->
        val pw = pendingImportPassword
        pendingImportPassword = null
        if (uri == null || pw == null) return@registerForActivityResult
        try {
            val raw = contentResolver.openInputStream(uri)?.bufferedReader()?.use { it.readText() } ?: return@registerForActivityResult
            vm.importVaultJson(raw, pw) { res ->
                res.onFailure {
                    Toast.makeText(this, it.message ?: "Import failed", Toast.LENGTH_LONG).show()
                }
            }
        } catch (e: Exception) {
            Toast.makeText(this, "Read error: ${e.message}", Toast.LENGTH_LONG).show()
        }
    }

    private val openBookmarksImportLauncher = registerForActivityResult(
        ActivityResultContracts.OpenDocument()
    ) { uri ->
        if (uri == null) return@registerForActivityResult
        try {
            val raw = contentResolver.openInputStream(uri)?.bufferedReader()?.use { it.readText() } ?: return@registerForActivityResult
            vm.importBookmarksText(raw)
        } catch (e: Exception) {
            Toast.makeText(this, "Read error: ${e.message}", Toast.LENGTH_LONG).show()
        }
    }

    private val openPasswordsCsvLauncher = registerForActivityResult(
        ActivityResultContracts.OpenDocument()
    ) { uri ->
        if (uri == null) return@registerForActivityResult
        try {
            val raw = contentResolver.openInputStream(uri)?.bufferedReader()?.use { it.readText() } ?: return@registerForActivityResult
            vm.importPasswordsCsvText(raw)
        } catch (e: Exception) {
            Toast.makeText(this, "Read error: ${e.message}", Toast.LENGTH_LONG).show()
        }
    }

    private val requestDefaultBrowserLauncher = registerForActivityResult(
        ActivityResultContracts.StartActivityForResult()
    ) {
        vm.refreshDefaultBrowserStatus()
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)

        handleIncomingIntent(intent)

        val bioAvailable = BiometricManager.from(this)
            .canAuthenticate(BiometricManager.Authenticators.BIOMETRIC_STRONG) == BiometricManager.BIOMETRIC_SUCCESS

        setContent {
            val uiState by vm.uiState.collectAsState()
            MoonBrowserTheme(
                themePreset = uiState.settings.themePreset,
                accentHex = uiState.settings.accentHex,
                highContrast = uiState.settings.highContrast
            ) {
                BrowserScreen(
                    vm = vm,
                    biometricAvailable = bioAvailable,
                    onRequestBiometricUnlock = { launchBiometricUnlock() },
                    onRequestEnableBiometric = { launchBiometricEnable() },
                    onExportVaultFile = { pw ->
                        pendingExportPassword = pw
                        createExportLauncher.launch("moonbrowser-backup.moonvault")
                    },
                    onImportVaultFile = { pw ->
                        pendingImportPassword = pw
                        openImportLauncher.launch(arrayOf("*/*"))
                    },
                    onPrintPage = { vm.printCurrentPage(this) },
                    onEnterPip = {
                        try {
                            val params = PictureInPictureParams.Builder()
                                .setAspectRatio(Rational(16, 9))
                                .build()
                            enterPictureInPictureMode(params)
                        } catch (_: Exception) {
                            Toast.makeText(this, "PiP unavailable on this screen", Toast.LENGTH_SHORT).show()
                        }
                    },
                    onOpenPrivateDnsSettings = {
                        try {
                            startActivity(Intent(Settings.ACTION_WIRELESS_SETTINGS))
                        } catch (_: Exception) {
                            startActivity(Intent(Settings.ACTION_SETTINGS))
                        }
                    },
                    onImportBookmarksFile = {
                        openBookmarksImportLauncher.launch(arrayOf("text/html", "application/json", "text/csv", "text/comma-separated-values", "*/*"))
                    },
                    onImportPasswordsCsvFile = {
                        openPasswordsCsvLauncher.launch(arrayOf("text/csv", "text/comma-separated-values", "*/*"))
                    },
                    onRequestDefaultBrowser = { launchDefaultBrowserPrompt() },
                    onScanSyncQr = { launchQrPhotoScan() },
                    onSecureScreenChanged = { setSecureWindow(it) }
                )
            }
        }
    }

    override fun onResume() {
        super.onResume()
        vm.refreshDefaultBrowserStatus()
        vm.resumePendingInstall()
    }

    // Under system memory pressure, free background tab WebViews (state is saved; they reload on tap).
    @Suppress("DEPRECATION")
    override fun onTrimMemory(level: Int) {
        super.onTrimMemory(level)
        if (level == android.content.ComponentCallbacks2.TRIM_MEMORY_RUNNING_LOW ||
            level == android.content.ComponentCallbacks2.TRIM_MEMORY_RUNNING_CRITICAL ||
            level >= android.content.ComponentCallbacks2.TRIM_MEMORY_BACKGROUND
        ) {
            vm.sleepInactiveTabsNow(quiet = true)
        }
    }

    override fun onStop() {
        super.onStop()
        vm.autosaveSessionIfDirty()
    }

    override fun onDestroy() {
        if (isFinishing) {
            vm.markCleanExit()
        } else {
            vm.autosaveSessionIfDirty()
        }
        super.onDestroy()
    }

    private fun launchDefaultBrowserPrompt() {
        try {
            val rm = getSystemService(RoleManager::class.java)
            if (rm != null && rm.isRoleAvailable(RoleManager.ROLE_BROWSER) && !rm.isRoleHeld(RoleManager.ROLE_BROWSER)) {
                requestDefaultBrowserLauncher.launch(rm.createRequestRoleIntent(RoleManager.ROLE_BROWSER))
                return
            }
        } catch (_: Throwable) {
        }
        try {
            startActivity(Intent(Settings.ACTION_MANAGE_DEFAULT_APPS_SETTINGS))
        } catch (_: Exception) {
            startActivity(Intent(Settings.ACTION_SETTINGS))
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        handleIncomingIntent(intent)
    }

    private fun launchQrPhotoScan() {
        try {
            val file = File(File(cacheDir, "qr").apply { mkdirs() }, "moon_qr_scan_${System.currentTimeMillis()}.jpg")
            pendingQrPhotoFile = file
            val uri = FileProvider.getUriForFile(this, "${packageName}.fileprovider", file)
            captureQrPhotoLauncher.launch(uri)
        } catch (e: Exception) {
            Toast.makeText(this, "Camera unavailable: ${e.message}", Toast.LENGTH_LONG).show()
        }
    }

    private fun setSecureWindow(secure: Boolean) {
        if (secure) {
            window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
        } else {
            window.clearFlags(WindowManager.LayoutParams.FLAG_SECURE)
        }
    }

    private fun handleIncomingIntent(intent: Intent?) {
        val dataUrl = intent?.dataString?.trim() ?: return
        if (TabWebViewPool.isBlockedScheme(dataUrl)) return
        when {
            dataUrl.startsWith("moonsync://", ignoreCase = true) -> {
                vm.setPendingSyncCode(dataUrl)
            }
            dataUrl.startsWith("http://", ignoreCase = true) ||
                dataUrl.startsWith("https://", ignoreCase = true) -> {
                vm.createTab(url = dataUrl, incognito = false)
            }
        }
    }

    private fun launchBiometricEnable() {
        val cipher = try {
            vm.vault.createBiometricEncryptCipher()
        } catch (e: Exception) {
            Toast.makeText(this, e.message ?: "Keystore unavailable", Toast.LENGTH_LONG).show()
            return
        }
        val prompt = BiometricPrompt(
            this,
            ContextCompat.getMainExecutor(this),
            object : BiometricPrompt.AuthenticationCallback() {
                override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult) {
                    result.cryptoObject?.cipher?.let { vm.finalizeEnableBiometric(it) }
                }
            }
        )
        val info = BiometricPrompt.PromptInfo.Builder()
            .setTitle("Enable Biometric Unlock")
            .setSubtitle("Protect your MoonBrowser Password Vault key in Android Keystore")
            .setNegativeButtonText("Cancel")
            .setAllowedAuthenticators(BiometricManager.Authenticators.BIOMETRIC_STRONG)
            .build()
        prompt.authenticate(info, BiometricPrompt.CryptoObject(cipher))
    }

    private fun launchBiometricUnlock() {
        val cipher = try {
            vm.vault.createBiometricDecryptCipher()
        } catch (e: Exception) {
            Toast.makeText(this, e.message ?: "Biometric key invalid", Toast.LENGTH_LONG).show()
            return
        }
        val prompt = BiometricPrompt(
            this,
            ContextCompat.getMainExecutor(this),
            object : BiometricPrompt.AuthenticationCallback() {
                override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult) {
                    result.cryptoObject?.cipher?.let { c ->
                        vm.finalizeBiometricUnlock(c) { err ->
                            Toast.makeText(this@MainActivity, err, Toast.LENGTH_LONG).show()
                        }
                    }
                }
            }
        )
        val info = BiometricPrompt.PromptInfo.Builder()
            .setTitle("Unlock MoonBrowser Vault")
            .setSubtitle("Verify your identity to access saved passwords")
            .setNegativeButtonText("Use Master Password")
            .setAllowedAuthenticators(BiometricManager.Authenticators.BIOMETRIC_STRONG)
            .build()
        prompt.authenticate(info, BiometricPrompt.CryptoObject(cipher))
    }
}
