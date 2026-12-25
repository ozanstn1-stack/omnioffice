package io.github.ozanstn1.pdfswissarmyknife

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.w3c.dom.Element
import java.io.File
import javax.xml.parsers.DocumentBuilderFactory

/** JVM guards for v10.2.0 Android manifest permissions, widget wiring, and print helpers. */
class AndroidV1020PluginsTest {
  private val androidNs = "http://schemas.android.com/apk/res/android"

  private fun locate(vararg candidates: String): File =
    candidates.map(::File).firstOrNull { it.isFile }
      ?: throw AssertionError("none of ${candidates.toList()} exists (working dir ${File(".").absolutePath})")

  private fun parseXml(file: File) =
    DocumentBuilderFactory.newInstance().apply { isNamespaceAware = true }.newDocumentBuilder().parse(file)

  private fun attr(element: Element, name: String): String? =
    element.getAttributeNS(androidNs, name).takeIf { it.isNotEmpty() }

  @Test
  fun manifestDeclaresUseBiometricPermission() {
    val manifest = parseXml(
      locate(
        "src/main/AndroidManifest.xml",
        "app/src/main/AndroidManifest.xml",
        "src-tauri/gen/android/app/src/main/AndroidManifest.xml",
      ),
    )
    val permissions = manifest.getElementsByTagName("uses-permission")
    val names = (0 until permissions.length).map { attr(permissions.item(it) as Element, "name") }
    assertTrue("USE_BIOMETRIC permission missing", names.contains("android.permission.USE_BIOMETRIC"))
  }

  @Test
  fun manifestRegistersWidgetReceiverAndMetadata() {
    val manifest = parseXml(
      locate(
        "src/main/AndroidManifest.xml",
        "app/src/main/AndroidManifest.xml",
        "src-tauri/gen/android/app/src/main/AndroidManifest.xml",
      ),
    )
    val receivers = manifest.getElementsByTagName("receiver")
    val widget = (0 until receivers.length)
      .map { receivers.item(it) as Element }
      .firstOrNull { attr(it, "name") == ".OmniOfficeWidgetProvider" }
    requireNotNull(widget) { "OmniOfficeWidgetProvider receiver missing" }
    assertEquals("true", attr(widget, "exported"))

    val actions = widget.getElementsByTagName("action")
    val actionNames = (0 until actions.length).map { attr(actions.item(it) as Element, "name") }
    assertTrue(actionNames.contains("android.appwidget.action.APPWIDGET_UPDATE"))

    val meta = widget.getElementsByTagName("meta-data")
    val metaMap = (0 until meta.length)
      .map { meta.item(it) as Element }
      .associate { attr(it, "name") to attr(it, "resource") }
    assertEquals("@xml/omnioffice_widget_info", metaMap["android.appwidget.provider"])
  }

  @Test
  fun widgetActionsMatchShortcutsXml() {
    val shortcuts = parseXml(
      locate(
        "src/main/res/xml/shortcuts.xml",
        "app/src/main/res/xml/shortcuts.xml",
        "src-tauri/gen/android/app/src/main/res/xml/shortcuts.xml",
      ),
    )
    val intents = shortcuts.getElementsByTagName("intent")
    val shortcutActions = (0 until intents.length)
      .mapNotNull { attr(intents.item(it) as Element, "action") }
      .toSet()
    val widgetActions = OmniOfficeWidgetActions.all().toSet()
    assertEquals(4, widgetActions.size)
    assertEquals(shortcutActions, widgetActions)
  }

  @Test
  fun printJobNamesSanitizesControlAndPathCharacters() {
    assertEquals("Fatura 2026 01", PrintJobNames.sanitize("  Fatura/2026:01\n\t  "))
    assertEquals("OmniOffice", PrintJobNames.sanitize("   ///   "))
    assertEquals(80, PrintJobNames.sanitize("A".repeat(120)).length)
  }
}
