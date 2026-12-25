package io.github.ozanstn1.pdfswissarmyknife

import android.app.Activity
import android.content.Context
import android.os.Bundle
import android.os.CancellationSignal
import android.os.ParcelFileDescriptor
import android.print.PageRange
import android.print.PrintAttributes
import android.print.PrintDocumentAdapter
import android.print.PrintDocumentInfo
import android.print.PrintManager
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.Plugin
import java.io.File
import java.io.FileInputStream
import java.io.FileOutputStream

@InvokeArg
class PrintPdfArgs {
  var path: String = ""
  var jobName: String = ""
}

object PrintJobNames {
  fun sanitize(raw: String, fallback: String = "OmniOffice"): String {
    val cleaned = raw
      .replace(Regex("[\\r\\n\\t\\\\/:*?\"<>|]+"), " ")
      .replace(Regex("\\s+"), " ")
      .trim()
      .take(80)
    return cleaned.ifBlank { fallback }
  }
}

private class PdfFilePrintAdapter(
  private val file: File,
  private val jobName: String,
) : PrintDocumentAdapter() {
  override fun onLayout(
    oldAttributes: PrintAttributes?,
    newAttributes: PrintAttributes,
    cancellationSignal: CancellationSignal?,
    callback: LayoutResultCallback?,
    extras: Bundle?,
  ) {
    if (cancellationSignal?.isCanceled == true) {
      callback?.onLayoutCancelled()
      return
    }
    val info = PrintDocumentInfo.Builder(jobName)
      .setContentType(PrintDocumentInfo.CONTENT_TYPE_DOCUMENT)
      .setPageCount(PrintDocumentInfo.PAGE_COUNT_UNKNOWN)
      .build()
    callback?.onLayoutFinished(info, true)
  }

  override fun onWrite(
    pages: Array<out PageRange>?,
    destination: ParcelFileDescriptor?,
    cancellationSignal: CancellationSignal?,
    callback: WriteResultCallback?,
  ) {
    if (destination == null) {
      callback?.onWriteFailed("missing print destination")
      return
    }
    if (cancellationSignal?.isCanceled == true) {
      callback?.onWriteCancelled()
      return
    }
    try {
      FileInputStream(file).use { input ->
        FileOutputStream(destination.fileDescriptor).use { output ->
          val buffer = ByteArray(16 * 1024)
          while (true) {
            if (cancellationSignal?.isCanceled == true) {
              callback?.onWriteCancelled()
              return
            }
            val read = input.read(buffer)
            if (read <= 0) break
            output.write(buffer, 0, read)
          }
          output.flush()
        }
      }
      callback?.onWriteFinished(arrayOf(PageRange.ALL_PAGES))
    } catch (error: Exception) {
      callback?.onWriteFailed(error.message ?: "could not write PDF to print spooler")
    }
  }
}

/**
 * Tauri mobile plugin behind `src-tauri/src/android_print.rs`.
 *
 * Uses Android's built-in `PrintManager` / `PrintDocumentAdapter` (`minSdk=24`)
 * with zero extra Gradle dependencies.
 */
@TauriPlugin
class PrintDocumentPlugin(private val host: Activity) : Plugin(host) {
  @Command
  fun printPdf(invoke: Invoke) {
    val args = try {
      invoke.parseArgs(PrintPdfArgs::class.java)
    } catch (_: Exception) {
      invoke.reject("invalid print arguments", "invalid_args")
      return
    }
    val file = File(args.path)
    if (!file.isFile) {
      invoke.reject("the PDF to print no longer exists", "print_missing")
      return
    }
    val jobName = PrintJobNames.sanitize(args.jobName, file.nameWithoutExtension.ifBlank { "OmniOffice" })
    host.runOnUiThread {
      try {
        val manager = host.getSystemService(Context.PRINT_SERVICE) as? PrintManager
        if (manager == null) {
          invoke.reject("print service unavailable", "print_unavailable")
          return@runOnUiThread
        }
        manager.print(jobName, PdfFilePrintAdapter(file, jobName), PrintAttributes.Builder().build())
        invoke.resolve()
      } catch (_: Exception) {
        invoke.reject("could not open the Android print dialog", "print_failed")
      }
    }
  }
}
