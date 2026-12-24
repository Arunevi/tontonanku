package id.tontonanku.app

import android.content.Context
import android.content.Intent
import android.net.wifi.WifiManager
import android.os.Build
import android.os.Bundle
import android.system.Os
import android.util.Log
import android.view.View
import androidx.activity.enableEdgeToEdge
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import java.io.File

class MainActivity : TauriActivity() {
  private var multicastLock: WifiManager.MulticastLock? = null

  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    prepareTools()
    // Dibuka ulang oleh sistem (mis. dari daftar aplikasi): tautan lama jangan diunduh lagi.
    val reopened = savedInstanceState != null || (intent?.flags ?: 0) and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY != 0
    if (!reopened) keepShared(intent)
    super.onCreate(savedInstanceState)
    // Isi aplikasi tidak tertutup bilah status, bilah navigasi, atau poni layar.
    findViewById<View>(android.R.id.content)?.let { root ->
      ViewCompat.setOnApplyWindowInsetsListener(root) { v, insets ->
        val bars = insets.getInsets(WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout() or WindowInsetsCompat.Type.ime())
        v.setPadding(bars.left, bars.top, bars.right, bars.bottom)
        WindowInsetsCompat.CONSUMED
      }
    }
    // Tanpa kunci ini banyak HP membuang paket siaran Wi-Fi, sehingga perangkat lain tidak terlihat.
    try {
      val wifi = applicationContext.getSystemService(Context.WIFI_SERVICE) as WifiManager
      multicastLock = wifi.createMulticastLock("tontonanku-lan").apply {
        setReferenceCounted(false)
        acquire()
      }
    } catch (e: Exception) {
      Log.w(TAG, "multicast lock gagal", e)
    }
  }

  /** Aplikasi sudah terbuka saat sesuatu dibagikan ke sini. Halamannya mengambil lewat takeShared. */
  override fun onNewIntent(intent: Intent) {
    keepShared(intent)
    super.onNewIntent(intent)
  }

  private fun keepShared(intent: Intent?) {
    if (intent?.action != Intent.ACTION_SEND) return
    val text = intent.getStringExtra(Intent.EXTRA_TEXT)?.trim()
    if (!text.isNullOrEmpty()) sharedText = text.take(4000)
  }

  override fun onDestroy() {
    multicastLock?.let { if (it.isHeld) it.release() }
    super.onDestroy()
  }

  /**
   * Python + yt-dlp, ffmpeg dan QuickJS dibawa di APK (berkas dari pustaka youtubedl-android).
   * Lokasinya diberikan ke kode Rust lewat variabel lingkungan. Rust membuka arsip Python dan
   * ffmpeg sendiri; di sini hanya yt-dlp yang disalin dari sumber daya APK, lalu penanda
   * "ttk-ytdlp" ditulis. Kelas Java pustaka itu sengaja tidak dipakai: di HP sungguhan
   * kelasnya gagal dimuat (ExceptionInInitializerError).
   */
  private fun prepareTools() {
    val toolsDir = File(noBackupFilesDir, "youtubedl-android")
    toolsDir.mkdirs()
    val error = File(toolsDir, "ttk-error")
    val marker = File(toolsDir, "ttk-ytdlp")
    val stamp = "${BuildConfig.VERSION_NAME}:${BuildConfig.VERSION_CODE}"
    try {
      Os.setenv("TONTONANKU_NATIVE_DIR", applicationInfo.nativeLibraryDir, true)
      Os.setenv("TONTONANKU_TOOLS_DIR", toolsDir.absolutePath, true)
      Os.setenv("TONTONANKU_CACHE_DIR", cacheDir.absolutePath, true)
      Os.setenv("TONTONANKU_APP_STAMP", stamp, true)
      Os.setenv("TONTONANKU_DEVICE_NAME", deviceName(), true)
    } catch (e: Exception) {
      Log.e(TAG, "setenv gagal", e)
    }
    error.delete()
    Thread {
      try {
        val ytdlp = File(File(toolsDir, "yt-dlp"), "yt-dlp")
        if (!ytdlp.isFile || !marker.isFile || marker.readText() != stamp) {
          marker.delete()
          ytdlp.parentFile?.mkdirs()
          val id = resources.getIdentifier("ytdlp", "raw", packageName)
          require(id != 0) { "yt-dlp tidak ada di APK" }
          val tmp = File(ytdlp.parentFile, "yt-dlp.tmp")
          resources.openRawResource(id).use { input -> tmp.outputStream().use { input.copyTo(it) } }
          if (!tmp.renameTo(ytdlp)) {
            tmp.copyTo(ytdlp, overwrite = true)
            tmp.delete()
          }
          marker.writeText(stamp)
        }
      } catch (e: Throwable) {
        Log.e(TAG, "yt-dlp gagal disalin", e)
        error.writeText(describe(e))
      }
    }.start()
  }

  /** Pesan galat beserta penyebabnya, supaya laporan dari HP bisa dilacak. */
  private fun describe(e: Throwable): String {
    val parts = mutableListOf<String>()
    var t: Throwable? = e
    while (t != null && parts.size < 4) {
      parts.add(listOfNotNull(t.javaClass.simpleName, t.message).joinToString(": "))
      t = t.cause
    }
    return parts.joinToString(" ← ")
  }

  private fun deviceName(): String {
    val maker = Build.MANUFACTURER.orEmpty().replaceFirstChar { it.uppercase() }
    val model = Build.MODEL.orEmpty()
    return if (model.startsWith(maker, ignoreCase = true)) model else "$maker $model".trim()
  }

  companion object {
    private const val TAG = "TontonanKu"
    private var sharedText: String? = null

    @Synchronized
    fun takeSharedText(): String? {
      val text = sharedText
      sharedText = null
      return text
    }
  }
}
