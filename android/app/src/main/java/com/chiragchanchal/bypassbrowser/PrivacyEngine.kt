// =============================================================================
// Bypass Browser (Android) — Privacy, Anti-Fingerprinting & Teardown Engine
// =============================================================================
// Author: Chirag Chanchal (chiragchanchal2345@gmail.com)
// Copyright (c) 2026 Chirag Chanchal | Open Source (MIT License)
// =============================================================================

package com.chiragchanchal.bypassbrowser

import android.content.Context
import android.webkit.CookieManager
import android.webkit.WebStorage
import android.webkit.WebView
import java.io.File
import java.net.URLEncoder
import java.security.SecureRandom

object PrivacyEngine {

    const val STARTPAGE_URI = "file:///android_asset/startpage/index.html"

    data class SessionIdentity(
        val salt: String,
        val vendor: String,
        val renderer: String,
        val cores: Int
    )

    private val gpuProfiles = listOf(
        "Google Inc. (NVIDIA)" to "ANGLE (NVIDIA, NVIDIA GeForce RTX 3060 Direct3D11 vs_5_0 ps_5_0, D3D11)",
        "Google Inc. (Intel)" to "ANGLE (Intel, Intel(R) Iris(R) Xe Graphics Direct3D11 vs_5_0 ps_5_0, D3D11)",
        "Google Inc. (AMD)" to "ANGLE (AMD, AMD Radeon(TM) Graphics Direct3D11 vs_5_0 ps_5_0, D3D11)",
        "Qualcomm" to "Adreno (TM) 740",
        "ARM" to "Mali-G715"
    )

    private val coreCounts = intArrayOf(4, 6, 8, 12)
    private val rng = SecureRandom()

    fun generateIdentity(): SessionIdentity {
        val bytes = ByteArray(16)
        rng.nextBytes(bytes)
        val salt = bytes.joinToString("") { "%02x".format(it) }
        val (vendor, renderer) = gpuProfiles[rng.nextInt(gpuProfiles.size)]
        val cores = coreCounts[rng.nextInt(coreCounts.size)]
        return SessionIdentity(salt, vendor, renderer, cores)
    }

    fun buildStealthScript(id: SessionIdentity): String = """
        (function() {
            const SESSION_SALT = "${id.salt}";
            const VENDOR = "${id.vendor}";
            const RENDERER = "${id.renderer}";
            const CORES = ${id.cores};

            try {
                Object.defineProperty(Navigator.prototype, 'hardwareConcurrency', {
                    get: () => CORES,
                    configurable: true
                });
            } catch(e) {}

            try {
                let hash = 0;
                for (let i = 0; i < SESSION_SALT.length; i++) {
                    hash = ((hash << 5) - hash) + SESSION_SALT.charCodeAt(i);
                    hash |= 0;
                }
                const pixelShift = (Math.abs(hash) % 7) + 1;

                if (typeof HTMLCanvasElement !== 'undefined') {
                    const origToDataURL = HTMLCanvasElement.prototype.toDataURL;
                    HTMLCanvasElement.prototype.toDataURL = function(...args) {
                        try {
                            const ctx = this.getContext('2d');
                            if (ctx && this.width > 0 && this.height > 0) {
                                const img = ctx.getImageData(0, 0, 1, 1);
                                img.data[0] = (img.data[0] ^ pixelShift) & 0xFF;
                                ctx.putImageData(img, 0, 0);
                            }
                        } catch(err) {}
                        return origToDataURL.apply(this, args);
                    };
                }

                if (typeof CanvasRenderingContext2D !== 'undefined') {
                    const origGetImageData = CanvasRenderingContext2D.prototype.getImageData;
                    CanvasRenderingContext2D.prototype.getImageData = function(...args) {
                        const data = origGetImageData.apply(this, args);
                        try {
                            if (data && data.data && data.data.length > 0) {
                                data.data[0] = (data.data[0] ^ pixelShift) & 0xFF;
                            }
                        } catch(err) {}
                        return data;
                    };
                }
            } catch(e) {}

            try {
                const hookGL = function(proto) {
                    if (!proto) return;
                    const origGetParam = proto.getParameter;
                    proto.getParameter = function(param) {
                        if (param === 37445 || param === 0x9245) return VENDOR;
                        if (param === 37446 || param === 0x9246) return RENDERER;
                        return origGetParam.apply(this, arguments);
                    };
                };
                if (typeof WebGLRenderingContext !== 'undefined') hookGL(WebGLRenderingContext.prototype);
                if (typeof WebGL2RenderingContext !== 'undefined') hookGL(WebGL2RenderingContext.prototype);
            } catch(e) {}

            try {
                for (let i = localStorage.length - 1; i >= 0; i--) {
                    const k = localStorage.key(i);
                    if (k && (k.startsWith('ideas4_') || k.includes('device') || k.includes('fingerprint') || k.includes('rated') || k.includes('vote'))) {
                        localStorage.removeItem(k);
                    }
                }
                for (let i = sessionStorage.length - 1; i >= 0; i--) {
                    const k = sessionStorage.key(i);
                    if (k && (k.startsWith('ideas4_') || k.includes('device') || k.includes('fingerprint') || k.includes('rated') || k.includes('vote'))) {
                        sessionStorage.removeItem(k);
                    }
                }
            } catch(e) {}
        })();
    """.trimIndent()

    /** Security-audited URL sanitizer: blocks dangerous pseudo-protocols. */
    fun parseInputToUri(raw: String): String {
        val text = raw.trim()
        if (text.isEmpty()) return STARTPAGE_URI

        val lower = text.lowercase()
        for (danger in arrayOf("javascript:", "vbscript:", "data:text/html")) {
            if (lower.startsWith(danger)) {
                return "https://duckduckgo.com/?q=${URLEncoder.encode(text, "UTF-8")}"
            }
        }

        if (lower.startsWith("http://") || lower.startsWith("https://")) {
            return text
        }
        if (text.contains(".") && !text.contains(" ")) {
            return "https://$text"
        }
        return "https://duckduckgo.com/?q=${URLEncoder.encode(text, "UTF-8")}"
    }

    /** Security check for WebView navigation interception. */
    fun isSafeNavigationUri(url: String): Boolean {
        val lower = url.lowercase()
        return lower.startsWith("http://") ||
            lower.startsWith("https://") ||
            lower.startsWith("file:///android_asset/startpage/")
    }

    fun wipeEphemeralData(
        context: Context,
        webViews: List<WebView>,
        preserveUpdates: Boolean = false
    ) {
        try {
            CookieManager.getInstance().apply {
                removeAllCookies(null)
                removeSessionCookies(null)
                flush()
            }
        } catch (_: Exception) {}

        try {
            WebStorage.getInstance().deleteAllData()
        } catch (_: Exception) {}

        for (wv in webViews) {
            try {
                wv.clearCache(true)
                wv.clearHistory()
                wv.clearFormData()
                wv.evaluateJavascript(
                    "try { localStorage.clear(); sessionStorage.clear(); } catch(e){}",
                    null
                )
            } catch (_: Exception) {}
        }

        deleteDirContents(context.cacheDir, preserveUpdates)
        context.codeCacheDir?.let { deleteDirContents(it, false) }
    }

    private fun deleteDirContents(dir: File?, preserveUpdates: Boolean) {
        if (dir == null || !dir.exists()) return
        dir.listFiles()?.forEach { child ->
            if (preserveUpdates && child.isDirectory && child.name == "updates") {
                return@forEach
            }
            if (child.isDirectory) {
                deleteDirContents(child, false)
            }
            child.delete()
        }
    }
}
