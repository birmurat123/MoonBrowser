package com.moonbrowser.android.storage

import java.io.File
import java.io.FileOutputStream
import java.nio.file.Files
import java.nio.file.StandardCopyOption

/** Crash-safe replace: write a temp file, flush it, then rename over the destination. */
object AtomicFiles {
    fun writeText(target: File, text: String) {
        target.parentFile?.let { if (!it.exists()) it.mkdirs() }
        val tmp = File(target.parentFile, target.name + ".tmp")
        FileOutputStream(tmp).use { out ->
            out.write(text.toByteArray(Charsets.UTF_8))
            out.flush()
            out.fd.sync()
        }
        Files.move(tmp.toPath(), target.toPath(), StandardCopyOption.REPLACE_EXISTING)
    }

    /** If `filename` already exists in `dir`, append ` (n)` before the extension. */
    fun uniqueName(dir: File, filename: String): String {
        if (!File(dir, filename).exists()) return filename
        val dot = filename.lastIndexOf('.')
        val base = if (dot > 0) filename.substring(0, dot) else filename
        val ext = if (dot > 0) filename.substring(dot) else ""
        var n = 1
        while (n < 1000) {
            val candidate = "$base ($n)$ext"
            if (!File(dir, candidate).exists()) return candidate
            n++
        }
        return "$base (${System.currentTimeMillis()})$ext"
    }
}
