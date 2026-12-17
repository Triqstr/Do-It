package io.github.triqstr.doit

import android.Manifest
import android.app.AlertDialog
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Environment
import android.provider.Settings
import androidx.activity.enableEdgeToEdge
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat

class MainActivity : TauriActivity() {
  /** Asked once each time Do It is opened, so "Not now" is respected. */
  private var asked = false

  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
    // Keep the page clear of the status bar, the navigation bar and the keyboard.
    ViewCompat.setOnApplyWindowInsetsListener(findViewById(android.R.id.content)) { v, insets ->
      val bars = insets.getInsets(
        WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout() or WindowInsetsCompat.Type.ime()
      )
      v.setPadding(bars.left, bars.top, bars.right, bars.bottom)
      WindowInsetsCompat.CONSUMED
    }
  }

  override fun onResume() {
    super.onResume()
    askForFiles()
  }

  /**
   * Do It keeps the list in a folder on the phone's storage (Internal storage/Do It)
   * so that Syncthing can share it with the PC. Android only allows that once
   * Do It may manage files.
   */
  private fun askForFiles() {
    if (asked) return
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
      if (Environment.isExternalStorageManager()) return
      asked = true
      AlertDialog.Builder(this)
        .setTitle("Let Do It use your files")
        .setMessage(
          "Do It keeps your list in the \"Do It\" folder on this phone, so Syncthing can share it with your PC.\n\n" +
            "On the next screen, turn on \"Allow access to manage all files\", then come back to Do It."
        )
        .setPositiveButton("Continue") { _, _ ->
          try {
            startActivity(
              Intent(Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION, Uri.parse("package:$packageName"))
            )
          } catch (e: Exception) {
            startActivity(Intent(Settings.ACTION_MANAGE_ALL_FILES_ACCESS_PERMISSION))
          }
        }
        .setNegativeButton("Not now", null)
        .show()
    } else if (checkSelfPermission(Manifest.permission.WRITE_EXTERNAL_STORAGE) != PackageManager.PERMISSION_GRANTED) {
      asked = true
      requestPermissions(arrayOf(Manifest.permission.WRITE_EXTERNAL_STORAGE), 1)
    }
  }
}
