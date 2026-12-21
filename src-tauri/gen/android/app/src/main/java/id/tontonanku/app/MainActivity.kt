package id.tontonanku.app

import android.content.Context
import android.net.wifi.WifiManager
import android.os.Build
import android.os.Bundle
import android.system.Os
import android.util.Log
import android.view.View
import androidx.activity.enableEdgeToEdge
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import com.yausername.ffmpeg.FFmpeg
import com.yausername.youtubedl_android.YoutubeDL
import java.io.File

class MainActivity : TauriActivity() {
  private var multicastLock: WifiManager.MulticastLock? = null

  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    prepareTools()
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

  override fun onDestroy() {
    multicastLock?.let { if (it.isHeld) it.release() }
    super.onDestroy()
  }

  /**
   * Python + yt-dlp, ffmpeg dan QuickJS dibawa di APK (pustaka youtubedl-android).
   * Lokasinya diberikan ke kode Rust lewat variabel lingkungan; arsipnya dibuka di latar
   * (hanya lama saat pertama dibuka), lalu berkas penanda "ttk-ready" ditulis.
   */
  private fun prepareTools() {
    val toolsDir = File(noBackupFilesDir, YoutubeDL.baseName)
    toolsDir.mkdirs()
    val ready = File(toolsDir, "ttk-ready")
    val error = File(toolsDir, "ttk-error")
    try {
      Os.setenv("TONTONANKU_NATIVE_DIR", applicationInfo.nativeLibraryDir, true)
      Os.setenv("TONTONANKU_TOOLS_DIR", toolsDir.absolutePath, true)
      Os.setenv("TONTONANKU_CACHE_DIR", cacheDir.absolutePath, true)
      Os.setenv("TONTONANKU_DEVICE_NAME", deviceName(), true)
    } catch (e: Exception) {
      Log.e(TAG, "setenv gagal", e)
    }
    // Setelah APK diperbarui, arsipnya mungkin perlu dibuka ulang: penanda versi lama dihapus.
    val stamp = "${BuildConfig.VERSION_NAME}:${BuildConfig.VERSION_CODE}"
    if (ready.exists() && ready.readText() != stamp) ready.delete()
    error.delete()
    Thread {
      try {
        YoutubeDL.getInstance().init(applicationContext)
        FFmpeg.getInstance().init(applicationContext)
        ready.writeText(stamp)
      } catch (e: Throwable) {
        Log.e(TAG, "alat pengunduh gagal disiapkan", e)
        error.writeText(e.message ?: e.javaClass.simpleName)
      }
    }.start()
  }

  private fun deviceName(): String {
    val maker = Build.MANUFACTURER.orEmpty().replaceFirstChar { it.uppercase() }
    val model = Build.MODEL.orEmpty()
    return if (model.startsWith(maker, ignoreCase = true)) model else "$maker $model".trim()
  }

  companion object {
    private const val TAG = "TontonanKu"
  }
}
