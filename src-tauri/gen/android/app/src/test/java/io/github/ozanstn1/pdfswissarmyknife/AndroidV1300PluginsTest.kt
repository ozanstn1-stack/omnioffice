package io.github.ozanstn1.pdfswissarmyknife

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.w3c.dom.Element
import java.io.File
import javax.xml.parsers.DocumentBuilderFactory

/** JVM guards for v13.0.0 Quick Settings tile registration and localized labels. */
class AndroidV1300PluginsTest {
  private val androidNs = "http://schemas.android.com/apk/res/android"

  private fun locate(vararg candidates: String): File =
    candidates.map(::File).firstOrNull { it.isFile }
      ?: throw AssertionError("none of ${candidates.toList()} exists (working dir ${File(".").absolutePath})")

  private fun parseXml(file: File) =
    DocumentBuilderFactory.newInstance().apply { isNamespaceAware = true }.newDocumentBuilder().parse(file)

  private fun attr(element: Element, name: String): String? =
    element.getAttributeNS(androidNs, name).takeIf { it.isNotEmpty() }

  @Test
  fun manifestDeclaresQuickScanTileServiceWithPermissionAndFilter() {
    val manifest = parseXml(
      locate(
        "src/main/AndroidManifest.xml",
        "app/src/main/AndroidManifest.xml",
        "src-tauri/gen/android/app/src/main/AndroidManifest.xml",
      ),
    )
    val services = manifest.getElementsByTagName("service")
    var found: Element? = null
    for (i in 0 until services.length) {
      val el = services.item(i) as Element
      if (attr(el, "name") == ".QuickScanTileService") {
        found = el
        break
      }
    }
    requireNotNull(found) { "QuickScanTileService missing from AndroidManifest.xml" }
    assertEquals("true", attr(found, "exported"))
    assertEquals("android.permission.BIND_QUICK_SETTINGS_TILE", attr(found, "permission"))
    assertEquals("@drawable/ic_quick_scan_tile", attr(found, "icon"))
    assertEquals("@string/quick_tile_scan_label", attr(found, "label"))

    val actions = found.getElementsByTagName("action")
    val actionNames = (0 until actions.length).mapNotNull { attr(actions.item(it) as Element, "name") }
    assertTrue("QS_TILE intent action missing", actionNames.contains("android.service.quicksettings.action.QS_TILE"))
  }

  @Test
  fun quickTileScanLabelExistsInEnglishAndTurkish() {
    for (rel in listOf("values/strings.xml", "values-tr/strings.xml")) {
      val xml = parseXml(
        locate(
          "src/main/res/$rel",
          "app/src/main/res/$rel",
          "src-tauri/gen/android/app/src/main/res/$rel",
        ),
      )
      val strings = xml.getElementsByTagName("string")
      val hasLabel = (0 until strings.length).any {
        val el = strings.item(it) as Element
        el.getAttribute("name") == "quick_tile_scan_label" && el.textContent.isNotBlank()
      }
      assertTrue("quick_tile_scan_label missing or blank in $rel", hasLabel)
    }
  }
}
