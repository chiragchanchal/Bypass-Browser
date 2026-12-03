// =============================================================================
// Bypass Browser (Android) — Extension Mode (CRX / XPI / ZIP / UserScript)
// =============================================================================
// Author: Chirag Chanchal (chiragchanchal2345@gmail.com)
// Copyright (c) 2026 Chirag Chanchal | Open Source (MIT License)
// =============================================================================

package com.chiragchanchal.bypassbrowser

import android.content.Context
import android.net.Uri
import org.json.JSONObject
import java.io.ByteArrayInputStream
import java.io.File
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.zip.ZipInputStream

class ExtensionManager(private val context: Context) {

    data class InstalledExtension(
        val folderName: String,
        val displayName: String,
        val version: String,
        val scripts: List<String>
    )

    val extensionsRoot: File
        get() = File(context.filesDir, "extensions").apply { mkdirs() }

    /** Imports .crx, .xpi, .zip extension package or standalone .js userscript from SAF Uri. */
    fun importExtensionFromUri(uri: Uri, fileName: String): Result<InstalledExtension> {
        return try {
            val bytes = context.contentResolver.openInputStream(uri)?.use { it.readBytes() }
                ?: return Result.failure(IllegalStateException("Could not open selected file."))

            val safeName = fileName.replace(Regex("[^a-zA-Z0-9._-]"), "_")
            val baseName = safeName.substringBeforeLast('.')
            val targetDir = File(extensionsRoot, baseName)
            if (targetDir.exists()) targetDir.deleteRecursively()
            targetDir.mkdirs()

            if (safeName.endsWith(".js", ignoreCase = true)) {
                val scriptFile = File(targetDir, safeName)
                scriptFile.writeBytes(bytes)
                val manifest = JSONObject().apply {
                    put("manifest_version", 3)
                    put("name", baseName)
                    put("version", "1.0")
                    put("content_scripts", org.json.JSONArray().apply {
                        put(JSONObject().apply {
                            put("js", org.json.JSONArray().put(safeName))
                        })
                    })
                }
                File(targetDir, "manifest.json").writeText(manifest.toString(2))
            } else {
                val zipBytes = extractZipPayload(bytes)
                unpackZipSecure(zipBytes, targetDir)
                if (!File(targetDir, "manifest.json").exists()) {
                    targetDir.deleteRecursively()
                    return Result.failure(IllegalArgumentException("manifest.json missing inside extension package."))
                }
            }

            val parsed = parseExtensionDir(targetDir)
                ?: return Result.failure(IllegalStateException("Failed to parse manifest.json."))
            Result.success(parsed)
        } catch (ex: Exception) {
            Result.failure(ex)
        }
    }

    fun listInstalledExtensions(): List<InstalledExtension> {
        val dirs = extensionsRoot.listFiles { f -> f.isDirectory && File(f, "manifest.json").exists() }
            ?: return emptyList()
        return dirs.mapNotNull { parseExtensionDir(it) }
    }

    fun removeAllExtensions() {
        extensionsRoot.listFiles()?.forEach { it.deleteRecursively() }
    }

    fun buildCombinedExtensionPayload(): String {
        val list = listInstalledExtensions()
        if (list.isEmpty()) return ""
        val sb = StringBuilder()
        for (ext in list) {
            for (code in ext.scripts) {
                sb.append("\ntry {\n").append(code).append("\n} catch(e) {}\n")
            }
        }
        return sb.toString()
    }

    private fun parseExtensionDir(dir: File): InstalledExtension? {
        return try {
            val json = JSONObject(File(dir, "manifest.json").readText())
            val name = json.optString("name", dir.name)
            val version = json.optString("version", "1.0")
            val scripts = mutableListOf<String>()

            val csArray = json.optJSONArray("content_scripts")
            if (csArray != null) {
                for (i in 0 until csArray.length()) {
                    val entry = csArray.optJSONObject(i) ?: continue
                    val jsArr = entry.optJSONArray("js") ?: continue
                    for (j in 0 until jsArr.length()) {
                        val rel = jsArr.optString(j)
                        if (rel.isNotBlank() && !rel.contains("..")) {
                            val jsFile = File(dir, rel)
                            if (jsFile.isFile) {
                                scripts.add(jsFile.readText())
                            }
                        }
                    }
                }
            }
            InstalledExtension(dir.name, name, version, scripts)
        } catch (_: Exception) {
            null
        }
    }

    private fun extractZipPayload(data: ByteArray): ByteArray {
        // ZIP / XPI magic bytes
        if (data.size >= 4 &&
            data[0] == 0x50.toByte() && data[1] == 0x4B.toByte() &&
            data[2] == 0x03.toByte() && data[3] == 0x04.toByte()
        ) {
            return data
        }

        // Chrome CRX magic bytes ('Cr24')
        if (data.size >= 16 &&
            data[0] == 'C'.code.toByte() && data[1] == 'r'.code.toByte() &&
            data[2] == '2'.code.toByte() && data[3] == '4'.code.toByte()
        ) {
            val buf = ByteBuffer.wrap(data).order(ByteOrder.LITTLE_ENDIAN)
            val version = buf.getInt(4)
            val offset = when (version) {
                3 -> 12 + buf.getInt(8)
                2 -> 16 + buf.getInt(8) + buf.getInt(12)
                else -> throw IllegalArgumentException("Unsupported CRX version $version")
            }
            if (offset >= data.size || offset < 0) {
                throw IllegalArgumentException("Invalid CRX header length")
            }
            return data.copyOfRange(offset, data.size)
        }
        throw IllegalArgumentException("Unsupported extension format (use .crx, .xpi, .zip, or .js)")
    }

    private fun unpackZipSecure(zipBytes: ByteArray, destDir: File) {
        val canonicalDest = destDir.canonicalPath
        ZipInputStream(ByteArrayInputStream(zipBytes)).use { zis ->
            var entry = zis.nextEntry
            while (entry != null) {
                val outFile = File(destDir, entry.name)
                // Security: Zip-Slip prevention
                if (!outFile.canonicalPath.startsWith(canonicalDest + File.separator)) {
                    throw SecurityException("Blocked path traversal entry: ${entry.name}")
                }
                if (entry.isDirectory) {
                    outFile.mkdirs()
                } else {
                    outFile.parentFile?.mkdirs()
                    outFile.outputStream().use { zis.copyTo(it) }
                }
                zis.closeEntry()
                entry = zis.nextEntry
            }
        }
    }
}
