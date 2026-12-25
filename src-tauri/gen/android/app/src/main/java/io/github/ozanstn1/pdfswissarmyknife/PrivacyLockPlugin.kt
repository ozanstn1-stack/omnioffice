package io.github.ozanstn1.pdfswissarmyknife

import android.app.Activity
import android.app.KeyguardManager
import android.content.Context
import android.content.pm.PackageManager
import android.hardware.biometrics.BiometricManager
import android.hardware.biometrics.BiometricPrompt
import android.os.Build
import android.os.CancellationSignal
import android.view.WindowManager
import androidx.annotation.RequiresApi
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.util.concurrent.atomic.AtomicBoolean

@InvokeArg
class ScreenSecureArgs {
  var enabled: Boolean = false
}

@InvokeArg
class BiometricAuthArgs {
  var title: String = "OmniOffice"
  var subtitle: String = ""
}

/**
 * Tauri mobile plugin behind `src-tauri/src/android_privacy.rs`.
 *
 * Uses only platform Android APIs (`FLAG_SECURE` and
 * `android.hardware.biometrics.BiometricPrompt`) so no extra Gradle
 * dependency is needed. Every `Invoke` answer is guarded by an [AtomicBoolean]
 * because Tauri's bridge must be resolved or rejected at most once.
 */
@TauriPlugin
class PrivacyLockPlugin(private val host: Activity) : Plugin(host) {
  @Command
  fun setScreenSecure(invoke: Invoke) {
    val args = try {
      invoke.parseArgs(ScreenSecureArgs::class.java)
    } catch (_: Exception) {
      invoke.reject("invalid screen security arguments", "invalid_args")
      return
    }
    host.runOnUiThread {
      try {
        if (args.enabled) {
          host.window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
        } else {
          host.window.clearFlags(WindowManager.LayoutParams.FLAG_SECURE)
        }
        invoke.resolve()
      } catch (_: Exception) {
        invoke.reject("could not update screen security", "secure_flag_failed")
      }
    }
  }

  @Command
  fun biometricStatus(invoke: Invoke) {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.P) {
      invoke.resolve(JSObject().put("available", false).put("enrolled", false))
      return
    }
    val status = try {
      if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
        biometricStatusApi30()
      } else {
        biometricStatusLegacy()
      }
    } catch (_: Exception) {
      false to false
    }
    invoke.resolve(JSObject().put("available", status.first).put("enrolled", status.second))
  }

  @RequiresApi(Build.VERSION_CODES.R)
  private fun biometricStatusApi30(): Pair<Boolean, Boolean> {
    val manager = host.getSystemService(BiometricManager::class.java)
    val authenticators =
      BiometricManager.Authenticators.BIOMETRIC_WEAK or BiometricManager.Authenticators.DEVICE_CREDENTIAL
    val result = manager?.canAuthenticate(authenticators) ?: BiometricManager.BIOMETRIC_ERROR_NO_HARDWARE
    val enrolled = result == BiometricManager.BIOMETRIC_SUCCESS
    val available = enrolled || result == BiometricManager.BIOMETRIC_ERROR_NONE_ENROLLED
    return available to enrolled
  }

  @Suppress("DEPRECATION")
  private fun biometricStatusLegacy(): Pair<Boolean, Boolean> {
    val hasFp = host.packageManager.hasSystemFeature(PackageManager.FEATURE_FINGERPRINT)
    val keyguard = host.getSystemService(Context.KEYGUARD_SERVICE) as? KeyguardManager
    val secure = keyguard?.isDeviceSecure == true
    return (hasFp || secure) to (hasFp || secure)
  }

  @Command
  fun authenticate(invoke: Invoke) {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.P) {
      invoke.reject("biometric authentication requires Android 9+", "biometric_unavailable")
      return
    }
    val args = try {
      invoke.parseArgs(BiometricAuthArgs::class.java)
    } catch (_: Exception) {
      invoke.reject("invalid biometric arguments", "invalid_args")
      return
    }
    val answered = AtomicBoolean(false)
    val resolveOnce: (Boolean) -> Unit = { authenticated ->
      if (answered.compareAndSet(false, true)) {
        invoke.resolve(JSObject().put("authenticated", authenticated))
      }
    }
    val rejectOnce: (String, String) -> Unit = { message, code ->
      if (answered.compareAndSet(false, true)) {
        invoke.reject(message, code)
      }
    }
    host.runOnUiThread {
      showBiometricPrompt(args, resolveOnce, rejectOnce)
    }
  }

  @RequiresApi(Build.VERSION_CODES.P)
  private fun showBiometricPrompt(
    args: BiometricAuthArgs,
    resolveOnce: (Boolean) -> Unit,
    rejectOnce: (String, String) -> Unit,
  ) {
    try {
      val builder = BiometricPrompt.Builder(host)
        .setTitle(args.title.ifBlank { "OmniOffice" })
      if (args.subtitle.isNotBlank()) {
        builder.setSubtitle(args.subtitle)
      }
      if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
        val authenticators =
          BiometricManager.Authenticators.BIOMETRIC_WEAK or BiometricManager.Authenticators.DEVICE_CREDENTIAL
        builder.setAllowedAuthenticators(authenticators)
      } else {
        builder.setNegativeButton(host.getString(android.R.string.cancel), host.mainExecutor) { _, _ ->
          resolveOnce(false)
        }
      }
      val prompt = builder.build()
      val signal = CancellationSignal()
      val callback = object : BiometricPrompt.AuthenticationCallback() {
        override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult) {
          resolveOnce(true)
        }

        override fun onAuthenticationError(errorCode: Int, errString: CharSequence) {
          if (
            errorCode == BiometricPrompt.BIOMETRIC_ERROR_USER_CANCELED ||
            errorCode == BiometricPrompt.BIOMETRIC_ERROR_CANCELED
          ) {
            resolveOnce(false)
          } else {
            rejectOnce(errString.toString().ifBlank { "biometric authentication failed" }, "biometric_failed")
          }
        }
      }
      prompt.authenticate(signal, host.mainExecutor, callback)
    } catch (_: Exception) {
      rejectOnce("could not show biometric prompt", "biometric_failed")
    }
  }
}
