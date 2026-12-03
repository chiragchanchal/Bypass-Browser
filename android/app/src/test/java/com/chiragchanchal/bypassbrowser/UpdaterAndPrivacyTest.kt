package com.chiragchanchal.bypassbrowser

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class UpdaterAndPrivacyTest {

    @Test
    fun parsesVersionAndDetectsNewerRelease() {
        assertEquals(Triple(2, 0, 5), AppUpdater.parseVersionTuple("v2.0.5"))
        assertTrue(AppUpdater.isRemoteVersionNewer("2.0.1", null, "2.0.0", 20000))
        assertTrue(AppUpdater.isRemoteVersionNewer("2.0.0", 20005, "2.0.0", 20000))
        assertFalse(AppUpdater.isRemoteVersionNewer("2.0.0", 20000, "2.0.0", 20000))
    }

    @Test
    fun picksNewestAndroidApkAcrossGitHubApiAndManifest() {
        val manifestJson = """
            {
              "version": "2.0.1",
              "android_version_code": 20001,
              "release_notes": "CDN manifest",
              "platforms": {
                "android": "https://example.com/old.apk"
              }
            }
        """.trimIndent()

        val apiJson = """
            {
              "tag_name": "v2.0.3",
              "body": "Fresh GitHub Push",
              "assets": [
                {"name": "BypassBrowser-Windows-x64.zip", "browser_download_url": "https://example.com/win.zip"},
                {"name": "BypassBrowser-Android.apk", "browser_download_url": "https://example.com/BypassBrowser-Android.apk"}
              ]
            }
        """.trimIndent()

        val man = AppUpdater.parseVersionJson(manifestJson)
        val api = AppUpdater.parseGitHubReleaseJson(apiJson)
        val chosen = AppUpdater.pickHighestRemoteRelease("2.0.0", 20000, listOf(man, api))
        assertNotNull(chosen)
        assertEquals("2.0.3", chosen!!.versionName)
        assertEquals("https://example.com/BypassBrowser-Android.apk", chosen.apkDownloadUrl)

        assertNull(AppUpdater.pickHighestRemoteRelease("2.0.3", 20003, listOf(man, api)))
    }

    @Test
    fun sanitizerBlocksPseudoProtocolsAndBuildsSearchUri() {
        assertTrue(PrivacyEngine.parseInputToUri("javascript:alert(1)").startsWith("https://duckduckgo.com/?q="))
        assertTrue(PrivacyEngine.parseInputToUri("vbscript:msgbox(1)").startsWith("https://duckduckgo.com/?q="))
        assertEquals("https://example.com", PrivacyEngine.parseInputToUri("example.com"))
        assertFalse(PrivacyEngine.isSafeNavigationUri("javascript:void(0)"))
        assertTrue(PrivacyEngine.isSafeNavigationUri("https://example.com"))
    }
}
