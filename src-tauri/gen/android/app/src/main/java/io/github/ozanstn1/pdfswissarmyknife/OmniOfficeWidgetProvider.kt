package io.github.ozanstn1.pdfswissarmyknife

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.Context
import android.content.Intent
import android.widget.RemoteViews

object OmniOfficeWidgetActions {
  const val SCAN = MainActivity.ACTION_SHORTCUT_SCAN
  const val NEW_DOCUMENT = MainActivity.ACTION_SHORTCUT_NEW_DOCUMENT
  const val VAULT_SEARCH = MainActivity.ACTION_SHORTCUT_VAULT_SEARCH
  const val RECENT_FILES = MainActivity.ACTION_SHORTCUT_RECENT_FILES

  fun all(): List<String> = listOf(SCAN, NEW_DOCUMENT, VAULT_SEARCH, RECENT_FILES)
}

/**
 * Home screen quick-actions widget reusing the existing `MainActivity`
 * shortcut intents (`__action:*` tokens in `App.tsx`).
 */
class OmniOfficeWidgetProvider : AppWidgetProvider() {
  override fun onUpdate(context: Context, manager: AppWidgetManager, appWidgetIds: IntArray) {
    for (widgetId in appWidgetIds) {
      val views = RemoteViews(context.packageName, R.layout.widget_quick_actions)
      bindAction(context, views, R.id.widget_btn_scan, OmniOfficeWidgetActions.SCAN, 101)
      bindAction(context, views, R.id.widget_btn_new, OmniOfficeWidgetActions.NEW_DOCUMENT, 102)
      bindAction(context, views, R.id.widget_btn_vault, OmniOfficeWidgetActions.VAULT_SEARCH, 103)
      bindAction(context, views, R.id.widget_btn_recent, OmniOfficeWidgetActions.RECENT_FILES, 104)
      manager.updateAppWidget(widgetId, views)
    }
  }

  private fun bindAction(
    context: Context,
    views: RemoteViews,
    viewId: Int,
    action: String,
    requestCode: Int,
  ) {
    val intent = Intent(context, MainActivity::class.java).apply {
      this.action = action
      flags = Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP
    }
    val pending = PendingIntent.getActivity(
      context,
      requestCode,
      intent,
      PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
    )
    views.setOnClickPendingIntent(viewId, pending)
  }
}
