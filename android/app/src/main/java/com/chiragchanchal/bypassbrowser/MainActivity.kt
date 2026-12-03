// =============================================================================
// Bypass Browser (Android) — Main Browser Activity
// =============================================================================
// Author: Chirag Chanchal (chiragchanchal2345@gmail.com)
// Copyright (c) 2026 Chirag Chanchal | Open Source (MIT License)
// =============================================================================

package com.chiragchanchal.bypassbrowser

import android.annotation.SuppressLint
import android.content.Intent
import android.graphics.Bitmap
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.provider.OpenableColumns
import android.provider.Settings
import android.view.KeyEvent
import android.view.View
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputMethodManager
import android.webkit.CookieManager
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.ImageButton
import android.widget.ProgressBar
import android.widget.TextView
import android.widget.Toast
import androidx.activity.OnBackPressedCallback
import androidx.activity.result.contract.ActivityResultContracts
import androidx.appcompat.app.AlertDialog
import androidx.appcompat.app.AppCompatActivity
import androidx.webkit.ScriptHandler
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature

class MainActivity : AppCompatActivity() {

    private data class BrowserTab(
        val id: Int,
        val webView: WebView,
        var title: String = "Start",
        var currentUrl: String = PrivacyEngine.STARTPAGE_URI,
        var stealthHandler: ScriptHandler? = null
    )

    private lateinit var webContainer: FrameLayout
    private lateinit var urlInput: EditText
    private lateinit var pageProgress: ProgressBar
    private lateinit var btnTabs: TextView
    private lateinit var btnBack: TextView
    private lateinit var btnForward: TextView
    private lateinit var statusLabel: TextView

    private lateinit var extensionManager: ExtensionManager
    private var identity = PrivacyEngine.generateIdentity()
    private val tabs = mutableListOf<BrowserTab>()
    private var activeTabIndex = -1
    private var nextTabId = 1
    private var pendingUpdateApk: java.io.File? = null
    @Volatile
    private var updateWorkerActive = true

    private val installPermissionLauncher = registerForActivityResult(
        ActivityResultContracts.StartActivityForResult()
    ) {
        val apk = pendingUpdateApk
        if (apk != null && apk.exists() && AppUpdater.canInstallPackages(this)) {
            pendingUpdateApk = null
            AppUpdater.launchApkInstaller(this, apk)
        }
    }

    private val pickExtensionLauncher = registerForActivityResult(
        ActivityResultContracts.OpenDocument()
    ) { uri ->
        if (uri != null) {
            val fileName = resolveFileName(uri) ?: "extension.zip"
            val result = extensionManager.importExtensionFromUri(uri, fileName)
            result.onSuccess { ext ->
                refreshStealthScriptsAcrossTabs()
                Toast.makeText(this, "Extension '${ext.displayName}' installed!", Toast.LENGTH_SHORT).show()
                statusLabel.text = "🧩 Extension '${ext.displayName}' active"
            }.onFailure { err ->
                AlertDialog.Builder(this)
                    .setTitle("Extension Error")
                    .setMessage(err.message ?: "Failed to load extension.")
                    .setPositiveButton("OK", null)
                    .show()
            }
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContentView(R.layout.activity_main)

        extensionManager = ExtensionManager(this)
        PrivacyEngine.wipeEphemeralData(this, emptyList())

        webContainer = findViewById(R.id.webContainer)
        urlInput = findViewById(R.id.urlInput)
        pageProgress = findViewById(R.id.pageProgress)
        btnTabs = findViewById(R.id.btnTabs)
        btnBack = findViewById(R.id.btnBack)
        btnForward = findViewById(R.id.btnForward)
        statusLabel = findViewById(R.id.statusLabel)

        setupListeners()
        statusLabel.text = "🔒 Bypass (${identity.salt.take(6)}) · 0 traces"

        val initialUrl = intent?.dataString?.takeIf { PrivacyEngine.isSafeNavigationUri(it) }
            ?: PrivacyEngine.STARTPAGE_URI
        addTab(initialUrl)

        onBackPressedDispatcher.addCallback(this, object : OnBackPressedCallback(true) {
            override fun handleOnBackPressed() {
                val active = activeTab()?.webView
                if (active != null && active.canGoBack()) {
                    active.goBack()
                } else if (tabs.size > 1) {
                    closeActiveTab()
                } else {
                    finishAndRemoveTask()
                }
            }
        })

        startBackgroundUpdateLoop()
    }

    private fun setupListeners() {
        findViewById<ImageButton>(R.id.btnHome).setOnClickListener {
            activeTab()?.webView?.loadUrl(PrivacyEngine.STARTPAGE_URI)
        }

        urlInput.setOnEditorActionListener { _, actionId, event ->
            if (actionId == EditorInfo.IME_ACTION_GO ||
                (event?.keyCode == KeyEvent.KEYCODE_ENTER && event.action == KeyEvent.ACTION_DOWN)
            ) {
                val target = PrivacyEngine.parseInputToUri(urlInput.text.toString())
                activeTab()?.webView?.loadUrl(target)
                hideKeyboard()
                true
            } else false
        }

        btnTabs.setOnClickListener { showTabsDialog() }
        findViewById<TextView>(R.id.btnNewTab).setOnClickListener {
            addTab(PrivacyEngine.STARTPAGE_URI)
        }
        findViewById<TextView>(R.id.btnExtensions).setOnClickListener { showExtensionMenu() }
        findViewById<TextView>(R.id.btnReset).setOnClickListener { performFreshReset() }
        findViewById<TextView>(R.id.btnAbout).setOnClickListener { showAboutDialog() }

        btnBack.setOnClickListener {
            activeTab()?.webView?.let { if (it.canGoBack()) it.goBack() }
        }
        btnForward.setOnClickListener {
            activeTab()?.webView?.let { if (it.canGoForward()) it.goForward() }
        }
        findViewById<TextView>(R.id.btnReload).setOnClickListener {
            activeTab()?.webView?.reload()
        }
    }

    @SuppressLint("SetJavaScriptEnabled")
    private fun createConfiguredWebView(tabId: Int): Pair<WebView, ScriptHandler?> {
        val wv = WebView(this).apply {
            layoutParams = FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT
            )
            setBackgroundColor(getColor(R.color.bg_root))
        }

        CookieManager.getInstance().setAcceptCookie(true)
        CookieManager.getInstance().setAcceptThirdPartyCookies(wv, false)

        wv.settings.apply {
            javaScriptEnabled = true
            domStorageEnabled = true
            @Suppress("DEPRECATION")
            saveFormData = false
            cacheMode = WebSettings.LOAD_NO_CACHE
            allowFileAccess = false
            allowContentAccess = false
            mixedContentMode = WebSettings.MIXED_CONTENT_NEVER_ALLOW
            useWideViewPort = true
            loadWithOverviewMode = true
            builtInZoomControls = true
            displayZoomControls = false
        }

        var scriptHandler: ScriptHandler? = null
        if (WebViewFeature.isFeatureSupported(WebViewFeature.DOCUMENT_START_SCRIPT)) {
            val combined = PrivacyEngine.buildStealthScript(identity) +
                extensionManager.buildCombinedExtensionPayload()
            scriptHandler = WebViewCompat.addDocumentStartJavaScript(wv, combined, setOf("*"))
        }

        wv.webViewClient = object : WebViewClient() {
            override fun shouldOverrideUrlLoading(
                view: WebView?,
                request: WebResourceRequest?
            ): Boolean {
                val url = request?.url?.toString() ?: return false
                return !PrivacyEngine.isSafeNavigationUri(url)
            }

            override fun onPageStarted(view: WebView?, url: String?, favicon: Bitmap?) {
                super.onPageStarted(view, url, favicon)
                val safeUrl = url ?: return
                tabs.find { it.id == tabId }?.currentUrl = safeUrl
                if (activeTab()?.id == tabId) {
                    updateUrlBar(safeUrl)
                    updateNavButtons()
                }
                // Fallback injection if DOCUMENT_START_SCRIPT is unavailable
                if (!WebViewFeature.isFeatureSupported(WebViewFeature.DOCUMENT_START_SCRIPT)) {
                    view?.evaluateJavascript(
                        PrivacyEngine.buildStealthScript(identity) +
                            extensionManager.buildCombinedExtensionPayload(),
                        null
                    )
                }
            }

            override fun onPageFinished(view: WebView?, url: String?) {
                super.onPageFinished(view, url)
                val safeUrl = url ?: return
                tabs.find { it.id == tabId }?.currentUrl = safeUrl
                if (activeTab()?.id == tabId) {
                    updateUrlBar(safeUrl)
                    updateNavButtons()
                    statusLabel.text = "🔒 Bypass (${identity.salt.take(6)}) · 0 traces"
                }
            }
        }

        wv.webChromeClient = object : WebChromeClient() {
            override fun onProgressChanged(view: WebView?, newProgress: Int) {
                if (activeTab()?.id == tabId) {
                    if (newProgress in 1..99) {
                        pageProgress.visibility = View.VISIBLE
                        pageProgress.progress = newProgress
                    } else {
                        pageProgress.visibility = View.GONE
                    }
                }
            }

            override fun onReceivedTitle(view: WebView?, title: String?) {
                if (!title.isNullOrBlank()) {
                    tabs.find { it.id == tabId }?.title = title
                }
            }
        }

        return wv to scriptHandler
    }

    private fun addTab(url: String) {
        val tabId = nextTabId++
        val (wv, handler) = createConfiguredWebView(tabId)
        val tab = BrowserTab(id = tabId, webView = wv, currentUrl = url, stealthHandler = handler)
        tabs.add(tab)
        webContainer.addView(wv)
        switchTab(tabs.lastIndex)
        wv.loadUrl(url)
    }

    private fun switchTab(index: Int) {
        if (index !in tabs.indices) return
        activeTabIndex = index
        tabs.forEachIndexed { idx, tab ->
            tab.webView.visibility = if (idx == index) View.VISIBLE else View.GONE
        }
        btnTabs.text = tabs.size.toString()
        updateUrlBar(tabs[index].currentUrl)
        updateNavButtons()
    }

    private fun closeActiveTab() {
        if (tabs.size <= 1) {
            activeTab()?.webView?.loadUrl(PrivacyEngine.STARTPAGE_URI)
            return
        }
        val removed = tabs.removeAt(activeTabIndex)
        removed.stealthHandler?.remove()
        webContainer.removeView(removed.webView)
        removed.webView.destroy()
        switchTab((activeTabIndex - 1).coerceAtLeast(0))
    }

    private fun activeTab(): BrowserTab? = tabs.getOrNull(activeTabIndex)

    private fun updateUrlBar(url: String) {
        if (url == PrivacyEngine.STARTPAGE_URI || url.contains("startpage/index.html")) {
            urlInput.setText("")
        } else {
            urlInput.setText(url)
        }
    }

    private fun updateNavButtons() {
        val wv = activeTab()?.webView
        btnBack.alpha = if (wv?.canGoBack() == true) 1.0f else 0.35f
        btnForward.alpha = if (wv?.canGoForward() == true) 1.0f else 0.35f
    }

    private fun refreshStealthScriptsAcrossTabs() {
        if (!WebViewFeature.isFeatureSupported(WebViewFeature.DOCUMENT_START_SCRIPT)) return
        val combined = PrivacyEngine.buildStealthScript(identity) +
            extensionManager.buildCombinedExtensionPayload()
        for (tab in tabs) {
            tab.stealthHandler?.remove()
            tab.stealthHandler = WebViewCompat.addDocumentStartJavaScript(tab.webView, combined, setOf("*"))
        }
    }

    private fun performFreshReset() {
        identity = PrivacyEngine.generateIdentity()
        PrivacyEngine.wipeEphemeralData(this, tabs.map { it.webView }, preserveUpdates = true)
        refreshStealthScriptsAcrossTabs()

        activeTab()?.let { tab ->
            if (tab.currentUrl.contains("startpage")) {
                tab.webView.loadUrl(PrivacyEngine.STARTPAGE_URI)
            } else {
                tab.webView.reload()
            }
        }
        statusLabel.text = "✨ Fresh (${identity.salt.take(6)}) · Wiped!"
        Toast.makeText(this, "Clean Slate Reset Complete!", Toast.LENGTH_SHORT).show()
    }

    private fun showTabsDialog() {
        val labels = tabs.mapIndexed { idx, t ->
            val prefix = if (idx == activeTabIndex) "● " else ""
            "$prefix${t.title.take(28)}"
        }.toTypedArray()

        AlertDialog.Builder(this)
            .setTitle("Active Tabs (${tabs.size})")
            .setItems(labels) { _, which -> switchTab(which) }
            .setPositiveButton("New Tab") { _, _ -> addTab(PrivacyEngine.STARTPAGE_URI) }
            .setNeutralButton("Close Current") { _, _ -> closeActiveTab() }
            .show()
    }

    private fun showExtensionMenu() {
        val installed = extensionManager.listInstalledExtensions()
        val items = arrayOf(
            "📦 Install Extension (.crx / .xpi / .zip / .js)",
            "📋 Installed Extensions (${installed.size})",
            "🗑 Clear All Extensions"
        )
        AlertDialog.Builder(this)
            .setTitle("Extension Mode")
            .setItems(items) { _, which ->
                when (which) {
                    0 -> pickExtensionLauncher.launch(arrayOf("*/*"))
                    1 -> {
                        val msg = if (installed.isEmpty()) {
                            "No extensions installed yet.\n\nTap 'Install Extension' to load any Chrome .crx, Firefox .xpi, .zip, or .js userscript."
                        } else {
                            installed.mapIndexed { i, e -> "${i + 1}. ${e.displayName} v${e.version} (${e.scripts.size} scripts)" }
                                .joinToString("\n")
                        }
                        AlertDialog.Builder(this)
                            .setTitle("Active Extensions")
                            .setMessage(msg)
                            .setPositiveButton("OK", null)
                            .show()
                    }
                    2 -> {
                        extensionManager.removeAllExtensions()
                        refreshStealthScriptsAcrossTabs()
                        Toast.makeText(this, "Extensions removed", Toast.LENGTH_SHORT).show()
                    }
                }
            }
            .show()
    }

    private fun showAboutDialog() {
        val msg = """
            Bypass Browser v${BuildConfig.VERSION_NAME} (Android)
            Created by: ${BuildConfig.APP_AUTHOR}
            Email: ${BuildConfig.APP_EMAIL}
            License: ${BuildConfig.APP_LICENSE}

            Features:
            • Zero Persistent Storage (Cleared on exit & reset)
            • Hardware & Canvas Anti-Fingerprinting Engine
            • Chrome .crx / Firefox .xpi / UserScript Extension Mode
            • 1-Click Fresh Reset
        """.trimIndent()

        AlertDialog.Builder(this)
            .setTitle("About Bypass Browser")
            .setMessage(msg)
            .setPositiveButton("OK", null)
            .setNegativeButton("Check Updates") { _, _ ->
                checkAndInstallUpdate(manual = true)
            }
            .setNeutralButton("GitHub") { _, _ ->
                activeTab()?.webView?.loadUrl(BuildConfig.REPO_URL)
            }
            .show()
    }

    private fun startBackgroundUpdateLoop() {
        Thread {
            try {
                Thread.sleep(2500)
                while (updateWorkerActive && !isFinishing) {
                    if (checkAndInstallUpdateSync(manual = false)) {
                        break
                    }
                    Thread.sleep(1_800_000)
                }
            } catch (_: InterruptedException) {}
        }.apply {
            isDaemon = true
            start()
        }
    }

    private fun checkAndInstallUpdate(manual: Boolean) {
        if (manual) {
            statusLabel.text = "Checking GitHub for updates..."
        }
        Thread {
            checkAndInstallUpdateSync(manual)
        }.apply {
            isDaemon = true
            start()
        }
    }

    private fun checkAndInstallUpdateSync(manual: Boolean): Boolean {
        val release = AppUpdater.checkForUpdate(BuildConfig.VERSION_NAME, BuildConfig.VERSION_CODE)
        if (release == null) {
            if (manual) {
                runOnUiThread {
                    if (!isFinishing) {
                        statusLabel.text = "🔒 Bypass (${identity.salt.take(6)}) · 0 traces"
                        Toast.makeText(
                            this,
                            "Bypass Browser v${BuildConfig.VERSION_NAME} is up to date.",
                            Toast.LENGTH_SHORT
                        ).show()
                    }
                }
            }
            return false
        }

        runOnUiThread {
            if (!isFinishing) {
                statusLabel.text = "⬇ Downloading v${release.versionName}..."
            }
        }

        return try {
            val apkFile = AppUpdater.downloadApk(this, release.apkDownloadUrl)
            runOnUiThread {
                if (!isFinishing) {
                    statusLabel.text = "📦 Installing v${release.versionName}..."
                    if (!AppUpdater.launchApkInstaller(this, apkFile)) {
                        pendingUpdateApk = apkFile
                        promptInstallUnknownAppsPermission(release.versionName)
                    }
                }
            }
            true
        } catch (ex: Exception) {
            if (manual) {
                runOnUiThread {
                    if (!isFinishing) {
                        Toast.makeText(
                            this,
                            "Update download failed: ${ex.message}",
                            Toast.LENGTH_LONG
                        ).show()
                    }
                }
            }
            false
        }
    }

    private fun promptInstallUnknownAppsPermission(remoteVer: String) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            AlertDialog.Builder(this)
                .setTitle("Install Update v$remoteVer")
                .setMessage("Update downloaded! Allow 'Install unknown apps' once so Bypass Browser can install updates directly from GitHub.")
                .setPositiveButton("Allow & Install") { _, _ ->
                    val intent = Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES).apply {
                        data = Uri.parse("package:$packageName")
                    }
                    installPermissionLauncher.launch(intent)
                }
                .setNegativeButton("Later", null)
                .show()
        }
    }

    private fun resolveFileName(uri: Uri): String? {
        contentResolver.query(uri, null, null, null, null)?.use { cursor ->
            if (cursor.moveToFirst()) {
                val idx = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME)
                if (idx >= 0) return cursor.getString(idx)
            }
        }
        return uri.lastPathSegment
    }

    private fun hideKeyboard() {
        val imm = getSystemService(INPUT_METHOD_SERVICE) as InputMethodManager
        imm.hideSoftInputFromWindow(urlInput.windowToken, 0)
    }

    override fun onDestroy() {
        updateWorkerActive = false
        PrivacyEngine.wipeEphemeralData(this, tabs.map { it.webView })
        tabs.forEach {
            it.stealthHandler?.remove()
            it.webView.destroy()
        }
        tabs.clear()
        super.onDestroy()
    }
}
