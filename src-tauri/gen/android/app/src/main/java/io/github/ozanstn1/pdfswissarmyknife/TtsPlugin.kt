package io.github.ozanstn1.pdfswissarmyknife

import android.app.Activity
import android.os.Build
import android.speech.tts.TextToSpeech
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import org.json.JSONArray
import java.util.Locale
import java.util.UUID

@InvokeArg
class TtsSpeakArgs {
  var text: String = ""
  var lang: String = "tr-TR"
  var rate: Float = 1.0f
  var pitch: Float = 1.0f
}

/** Pure JVM helpers for TTS bounds, locale normalization, and sentence chunking. */
object TtsParams {
  fun clampRate(rate: Float): Float = when {
    !rate.isFinite() -> 1.0f
    rate < 0.5f -> 0.5f
    rate > 2.0f -> 2.0f
    else -> rate
  }

  fun clampPitch(pitch: Float): Float = when {
    !pitch.isFinite() -> 1.0f
    pitch < 0.5f -> 0.5f
    pitch > 2.0f -> 2.0f
    else -> pitch
  }

  fun normalizeLocaleTag(raw: String): String {
    val clean = raw.trim().replace('_', '-')
    if (clean.isEmpty()) return "tr-TR"
    return when (clean.lowercase(Locale.ROOT)) {
      "tr" -> "tr-TR"
      "en" -> "en-US"
      "de" -> "de-DE"
      "fr" -> "fr-FR"
      "es" -> "es-ES"
      else -> clean
    }
  }

  fun chunkText(raw: String, maxLen: Int = 3500): List<String> {
    val text = raw.trim()
    if (text.isEmpty()) return emptyList()
    val cap = maxLen.coerceAtLeast(100)
    if (text.length <= cap) return listOf(text)
    val chunks = mutableListOf<String>()
    var start = 0
    while (start < text.length) {
      val end = (start + cap).coerceAtMost(text.length)
      if (end == text.length) {
        chunks.add(text.substring(start, end).trim())
        break
      }
      val slice = text.substring(start, end)
      val sentenceBreak = slice.lastIndexOfAny(charArrayOf('.', '!', '?', '\n'))
      val wordBreak = slice.lastIndexOf(' ')
      val splitAt = when {
        sentenceBreak >= cap / 2 -> start + sentenceBreak + 1
        wordBreak >= cap / 2 -> start + wordBreak + 1
        else -> end
      }
      val piece = text.substring(start, splitAt).trim()
      if (piece.isNotEmpty()) chunks.add(piece)
      start = splitAt
    }
    return chunks
  }
}

/**
 * Offline native Android Text-to-Speech bridge behind `src-tauri/src/android_tts.rs`.
 * Zero extra Gradle dependencies (`android.speech.tts.TextToSpeech`, `minSdk=24`).
 */
@TauriPlugin
class TtsPlugin(private val host: Activity) : Plugin(host) {
  @Volatile
  private var engine: TextToSpeech? = null
  @Volatile
  private var ready: Boolean = false
  private val pendingActions = mutableListOf<Pair<(TextToSpeech) -> Unit, (String) -> Unit>>()

  private fun failAllPending(message: String) {
    val queued = synchronized(pendingActions) {
      val copy = pendingActions.toList()
      pendingActions.clear()
      copy
    }
    engine = null
    ready = false
    queued.forEach { (_, fail) -> fail(message) }
  }

  private fun withEngine(onReady: (TextToSpeech) -> Unit, onFail: (String) -> Unit) {
    val current = engine
    if (current != null && ready) {
      onReady(current)
      return
    }
    synchronized(pendingActions) {
      pendingActions.add(onReady to onFail)
      if (engine != null) return
    }
    host.runOnUiThread {
      try {
        var created: TextToSpeech? = null
        created = TextToSpeech(host.applicationContext) { status ->
          val tts = created ?: engine
          if (status == TextToSpeech.SUCCESS && tts != null) {
            ready = true
            val queued = synchronized(pendingActions) {
              val copy = pendingActions.toList()
              pendingActions.clear()
              copy
            }
            queued.forEach { (readyCb, _) -> readyCb(tts) }
          } else {
            failAllPending("Android TextToSpeech initialization failed.")
          }
        }
        engine = created
      } catch (_: Exception) {
        failAllPending("Android TextToSpeech unavailable.")
      }
    }
  }

  @Command
  fun speak(invoke: Invoke) {
    val args = try {
      invoke.parseArgs(TtsSpeakArgs::class.java)
    } catch (_: Exception) {
      invoke.reject("invalid tts arguments", "invalid_args")
      return
    }
    val chunks = TtsParams.chunkText(args.text)
    if (chunks.isEmpty()) {
      invoke.reject("empty tts text", "empty_text")
      return
    }
    val tag = TtsParams.normalizeLocaleTag(args.lang)
    val rate = TtsParams.clampRate(args.rate)
    val pitch = TtsParams.clampPitch(args.pitch)
    withEngine(
      onReady = { tts ->
        try {
          tts.language = Locale.forLanguageTag(tag)
          tts.setSpeechRate(rate)
          tts.setPitch(pitch)
          chunks.forEachIndexed { idx, chunk ->
            val mode = if (idx == 0) TextToSpeech.QUEUE_FLUSH else TextToSpeech.QUEUE_ADD
            tts.speak(chunk, mode, null, "omnioffice-${UUID.randomUUID()}")
          }
          invoke.resolve()
        } catch (_: Exception) {
          invoke.reject("tts speak failed", "tts_failed")
        }
      },
      onFail = { msg -> invoke.reject(msg, "tts_unavailable") },
    )
  }

  @Command
  fun stop(invoke: Invoke) {
    try {
      engine?.stop()
    } catch (_: Exception) {
      // Stopping an uninitialized engine is safe to ignore.
    }
    invoke.resolve()
  }

  @Command
  fun listVoices(invoke: Invoke) {
    withEngine(
      onReady = { tts ->
        val out = JSONArray()
        val voices = try { tts.voices } catch (_: Exception) { null } ?: emptySet()
        for (voice in voices) {
          val obj = JSObject()
          obj.put("name", voice.name ?: "")
          obj.put("locale", voice.locale?.toLanguageTag() ?: "")
          obj.put("offline", !voice.isNetworkConnectionRequired)
          out.put(obj)
        }
        val res = JSObject()
        res.put("voices", out)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.LOLLIPOP) {
          invoke.resolve(res)
        } else {
          invoke.resolve(JSObject().put("voices", JSONArray()))
        }
      },
      onFail = { msg -> invoke.reject(msg, "tts_unavailable") },
    )
  }
}
