// =============================================================================
// Bypass Browser (Android) — GitHub-Synchronized Self-Updater
// =============================================================================
// Author: Chirag Chanchal (chiragchanchal2345@gmail.com)
// Copyright (c) 2026 Chirag Chanchal | Open Source (MIT License)
// =============================================================================

package com.chiragchanchal.bypassbrowser

import android.app.Activity
import android.content.Context
import android.content.Intent
import android.os.Build
import androidx.core.content.FileProvider
import org.json.JSONObject
import java.io.File
import java.io.FileOutputStream
import java.net.HttpURLConnection
import java.net.URL

object AppUpdater {

    const val VERSION_MANIFEST_URL =
        "https://raw.githubusercontent.com/chiragchanchal/Bypass-Browser/main/version.json"
    const val GITHUB_LATEST_RELEASE_API =
        "https://api.github.com/repos/chiragchanchal/Bypass-Browser/releases/latest"

    data class RemoteRelease(
        val versionName: String,
        val versionCode: Int?,
        val releaseNotes: String,
        val apkDownloadUrl: String
    )

    fun parseVersionTuple(version: String): Triple<Int, Int, Int> {
        val clean = version.trim().trimStart('v', 'V')
        val nums = clean.split('.').map { part ->
            part.takeWhile { it.isDigit() }.toIntOrNull() ?: 0
        }
        return Triple(
            nums.getOrElse(0) { 0 },
            nums.getOrElse(1) { 0 },
            nums.getOrElse(2) { 0 }
        )
    }

    fun compareVersionTuples(a: Triple<Int, Int, Int>, b: Triple<Int, Int, Int>): Int {
        if (a.first != b.first) return a.first.compareTo(b.first)
        if (a.second != b.second) return a.second.compareTo(b.second)
        return a.third.compareTo(b.third)
    }

    fun isRemoteVersionNewer(
        remoteVersionName: String,
        remoteVersionCode: Int?,
        localVersionName: String,
        localVersionCode: Int
    ): Boolean {
        val verCmp = compareVersionTuples(
            parseVersionTuple(remoteVersionName),
            parseVersionTuple(localVersionName)
        )
        if (verCmp > 0) return true
        if (verCmp < 0) return false
        return remoteVersionCode != null && remoteVersionCode > localVersionCode
    }

    fun parseVersionJson(rawJson: String): RemoteRelease? {
        return try {
            val obj = JSONObject(rawJson)
            val version = obj.optString("version", "").trim().trimStart('v', 'V')
            if (version.isEmpty()) return null

            val platforms = obj.optJSONObject("platforms")
            val apkUrl = platforms?.optString("android", "")?.trim().orEmpty()
            if (apkUrl.isEmpty()) return null

            val vCode = if (obj.has("android_version_code")) obj.optInt("android_version_code") else null
            val notes = obj.optString("release_notes", "Updated Android release v$version")
            RemoteRelease(version, vCode, notes, apkUrl)
        } catch (_: Exception) {
            null
        }
    }

    fun parseGitHubReleaseJson(rawJson: String): RemoteRelease? {
        return try {
            val obj = JSONObject(rawJson)
            val tag = obj.optString("tag_name", "").trim().trimStart('v', 'V')
            if (tag.isEmpty()) return null

            val assets = obj.optJSONArray("assets") ?: return null
            var apkUrl = ""
            for (i in 0 until assets.length()) {
                val asset = assets.optJSONObject(i) ?: continue
                val name = asset.optString("name", "")
                val url = asset.optString("browser_download_url", "")
                if (name.endsWith(".apk", ignoreCase = true) && url.isNotBlank()) {
                    apkUrl = url
                    if (name.contains("Android", ignoreCase = true)) break
                }
            }
            if (apkUrl.isEmpty()) return null

            val notes = obj.optString("body", "").trim().ifEmpty { "GitHub release v$tag" }
            RemoteRelease(tag, null, notes, apkUrl)
        } catch (_: Exception) {
            null
        }
    }

    fun pickHighestRemoteRelease(
        localVersionName: String,
        localVersionCode: Int,
        candidates: List<RemoteRelease?>
    ): RemoteRelease? {
        var best: RemoteRelease? = null
        for (cand in candidates) {
            if (cand == null) continue
            if (!isRemoteVersionNewer(
                    cand.versionName,
                    cand.versionCode,
                    localVersionName,
                    localVersionCode
                )
            ) {
                continue
            }
            if (best == null) {
                best = cand
            } else {
                val cmp = compareVersionTuples(
                    parseVersionTuple(cand.versionName),
                    parseVersionTuple(best.versionName)
                )
                if (cmp > 0 || (cmp == 0 && (cand.versionCode ?: 0) > (best.versionCode ?: 0))) {
                    best = cand
                }
            }
        }
        return best
    }

    fun checkForUpdate(localVersionName: String, localVersionCode: Int): RemoteRelease? {
        val fromApi = fetchText(GITHUB_LATEST_RELEASE_API)?.let(::parseGitHubReleaseJson)
        val fromManifest = fetchText(VERSION_MANIFEST_URL)?.let(::parseVersionJson)
        return pickHighestRemoteRelease(localVersionName, localVersionCode, listOf(fromApi, fromManifest))
    }

    fun downloadApk(context: Context, urlString: String): File {
        val updatesDir = File(context.cacheDir, "updates").apply { mkdirs() }
        val outFile = File(updatesDir, "BypassBrowser-Android.apk")
        if (outFile.exists()) outFile.delete()

        var currentUrl = urlString
        var conn: HttpURLConnection? = null
        for (hop in 0 until 6) {
            val c = (URL(currentUrl).openConnection() as HttpURLConnection).apply {
                instanceFollowRedirects = false
                connectTimeout = 12_000
                readTimeout = 45_000
                setRequestProperty("User-Agent", "BypassBrowser/${BuildConfig.VERSION_NAME} (Android)")
            }
            val code = c.responseCode
            if (code in listOf(301, 302, 303, 307, 308)) {
                val loc = c.getHeaderField("Location") ?: break
                c.disconnect()
                currentUrl = URL(URL(currentUrl), loc).toString()
                continue
            }
            conn = c
            break
        }

        val activeConn = conn ?: throw IllegalStateException("Too many redirects downloading update APK")
        try {
            if (activeConn.responseCode != HttpURLConnection.HTTP_OK) {
                throw IllegalStateException("Update server returned HTTP ${activeConn.responseCode}")
            }
            activeConn.inputStream.use { input ->
                FileOutputStream(outFile).use { output ->
                    input.copyTo(output)
                }
            }
            if (!outFile.exists() || outFile.length() < 10_000L) {
                throw IllegalStateException("Downloaded APK appears incomplete")
            }
            return outFile
        } finally {
            activeConn.disconnect()
        }
    }

    fun canInstallPackages(context: Context): Boolean {
        return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            context.packageManager.canRequestPackageInstalls()
        } else {
            true
        }
    }

    fun launchApkInstaller(activity: Activity, apkFile: File): Boolean {
        if (!canInstallPackages(activity)) {
            return false
        }
        val contentUri = FileProvider.getUriForFile(
            activity,
            "${activity.packageName}.fileprovider",
            apkFile
        )
        val intent = Intent(Intent.ACTION_VIEW).apply {
            setDataAndType(contentUri, "application/vnd.android.package-archive")
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        activity.startActivity(intent)
        return true
    }

    private fun fetchText(urlString: String): String? {
        return try {
            val conn = (URL(urlString).openConnection() as HttpURLConnection).apply {
                connectTimeout = 8_000
                readTimeout = 10_000
                setRequestProperty("User-Agent", "BypassBrowser/${BuildConfig.VERSION_NAME} (Android)")
                setRequestProperty("Accept", "application/vnd.github+json")
            }
            try {
                if (conn.responseCode == HttpURLConnection.HTTP_OK) {
                    conn.inputStream.bufferedReader().use { it.readText() }
                } else null
            } finally {
                conn.disconnect()
            }
        } catch (_: Exception) {
            null
        }
    }
}
