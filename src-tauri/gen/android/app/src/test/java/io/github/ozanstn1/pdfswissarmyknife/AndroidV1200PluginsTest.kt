package io.github.ozanstn1.pdfswissarmyknife

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.w3c.dom.Element
import java.io.File
import javax.xml.parsers.DocumentBuilderFactory

/** JVM guards for v12.0.0 offline Android TTS plugin helpers and manifest queries. */
class AndroidV1200PluginsTest {
  private val androidNs = "http://schemas.android.com/apk/res/android"

  private fun locate(vararg candidates: String): File =
    candidates.map(::File).firstOrNull { it.isFile }
      ?: throw AssertionError("none of ${candidates.toList()} exists (working dir ${File(".").absolutePath})")

  private fun parseXml(file: File) =
    DocumentBuilderFactory.newInstance().apply { isNamespaceAware = true }.newDocumentBuilder().parse(file)

  private fun attr(element: Element, name: String): String? =
    element.getAttributeNS(androidNs, name).takeIf { it.isNotEmpty() }

  @Test
  fun ttsParamsClampsRateAndPitch() {
    assertEquals(0.5f, TtsParams.clampRate(0.1f))
    assertEquals(2.0f, TtsParams.clampRate(5.0f))
    assertEquals(1.0f, TtsParams.clampRate(Float.NaN))
    assertEquals(1.25f, TtsParams.clampRate(1.25f))
    assertEquals(0.5f, TtsParams.clampPitch(0.2f))
    assertEquals(2.0f, TtsParams.clampPitch(3.0f))
  }

  @Test
  fun ttsParamsNormalizesLocaleAndChunksLongText() {
    assertEquals("tr-TR", TtsParams.normalizeLocaleTag("tr"))
    assertEquals("en-US", TtsParams.normalizeLocaleTag("en"))
    assertEquals("tr-TR", TtsParams.normalizeLocaleTag("   "))
    assertEquals("de-DE", TtsParams.normalizeLocaleTag("de_DE".replace('_', '-')))

    assertTrue(TtsParams.chunkText("   ").isEmpty())
    val sample = (1..200).joinToString(" ") { "Merhaba dunya." }
    val chunks = TtsParams.chunkText(sample, 250)
    assertTrue(chunks.size > 1)
    assertTrue(chunks.all { it.isNotEmpty() && it.length <= 250 })
  }

  @Test
  fun manifestQueriesTtsServiceIntent() {
    val manifest = parseXml(
      locate(
        "src/main/AndroidManifest.xml",
        "app/src/main/AndroidManifest.xml",
        "src-tauri/gen/android/app/src/main/AndroidManifest.xml",
      ),
    )
    val queries = manifest.getElementsByTagName("queries")
    assertTrue("queries block missing", queries.length > 0)
    val actions = manifest.getElementsByTagName("action")
    val names = (0 until actions.length).mapNotNull { attr(actions.item(it) as Element, "name") }
    assertTrue("TTS_SERVICE intent query missing", names.contains("android.intent.action.TTS_SERVICE"))
  }
}
