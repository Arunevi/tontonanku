package id.tontonanku.app

import android.app.PictureInPictureParams
import android.app.PictureInPictureUiState
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.graphics.Rect
import android.net.wifi.WifiManager
import android.os.Build
import android.os.Bundle
import android.system.Os
import android.util.Log
import android.util.Rational
import android.view.View
import android.webkit.WebView
import androidx.activity.enableEdgeToEdge
import androidx.annotation.RequiresApi
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import androidx.lifecycle.Lifecycle
import java.io.File

class MainActivity : TauriActivity() {
  private var multicastLock: WifiManager.MulticastLock? = null
  private var page: RustWebView? = null

  /** Masuk PiP sendiri saat aplikasi ditinggalkan (sedang memutar video). */
  private var autoPip = false
  private var pipRatio = Rational(16, 9)
  private var pipSource: Rect? = null

  override fun onCreate(savedInstanceState: Bundle?) {
    current = this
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

  // ---------- Pemutar video: putar di latar dan Picture in Picture ----------

  override fun onWebViewCreate(webView: WebView) {
    super.onWebViewCreate(webView)
    page = webView as? RustWebView
  }

  val pipSupported: Boolean
    get() = Build.VERSION.SDK_INT >= Build.VERSION_CODES.O && packageManager.hasSystemFeature(PackageManager.FEATURE_PICTURE_IN_PICTURE)

  /** `source` = letak gambar video di dalam WebView (piksel), untuk animasi masuk PiP. */
  fun setPip(auto: Boolean, width: Int, height: Int, source: Rect?) {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O || !pipSupported) return
    autoPip = auto
    if (width > 0 && height > 0) pipRatio = ratio(width, height)
    if (!isInPictureInPictureMode) {
      pipSource = source?.let { r ->
        val at = IntArray(2)
        page?.getLocationInWindow(at)
        Rect(r).apply { offset(at[0], at[1]) }
      }
    }
    try {
      setPictureInPictureParams(pipParams())
    } catch (e: Exception) {
      Log.w(TAG, "pengaturan PiP ditolak", e)
    }
  }

  /** `false` bila Android menolak, mis. PiP untuk TontonanKu dimatikan di Pengaturan HP. */
  fun enterPip(): Boolean {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O || !pipSupported) return false
    return try {
      enterPictureInPictureMode(pipParams())
    } catch (e: Exception) {
      Log.w(TAG, "PiP gagal dibuka", e)
      false
    }
  }

  @RequiresApi(Build.VERSION_CODES.O)
  private fun pipParams(): PictureInPictureParams {
    val builder = PictureInPictureParams.Builder().setAspectRatio(pipRatio).setSourceRectHint(pipSource)
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
      builder.setAutoEnterEnabled(autoPip).setSeamlessResizeEnabled(true)
    }
    return builder.build()
  }

  /** Android hanya menerima perbandingan sisi antara 1:2,39 dan 2,39:1. */
  private fun ratio(width: Int, height: Int): Rational {
    val r = width.toFloat() / height
    return when {
      r > 2.39f -> Rational(239, 100)
      r < 1 / 2.39f -> Rational(100, 239)
      else -> Rational(width, height)
    }
  }

  /** Android 8 sampai 11 belum punya PiP otomatis. */
  override fun onUserLeaveHint() {
    super.onUserLeaveHint()
    if (autoPip && Build.VERSION.SDK_INT < Build.VERSION_CODES.S) enterPip()
  }

  /** Android 15+: animasinya baru mulai, tombol di atas video disembunyikan lebih awal. */
  @RequiresApi(Build.VERSION_CODES.S)
  override fun onPictureInPictureUiStateChanged(pipState: PictureInPictureUiState) {
    super.onPictureInPictureUiStateChanged(pipState)
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.VANILLA_ICE_CREAM) {
      showPip(pipState.isTransitioningToPip || isInPictureInPictureMode)
    }
  }

  @RequiresApi(Build.VERSION_CODES.O)
  override fun onPictureInPictureModeChanged(isInPictureInPictureMode: Boolean, newConfig: Configuration) {
    super.onPictureInPictureModeChanged(isInPictureInPictureMode, newConfig)
    showPip(isInPictureInPictureMode)
    // Jendela PiP ditutup pengguna (bukan dibesarkan lagi): videonya dijeda.
    if (!isInPictureInPictureMode && !lifecycle.currentState.isAtLeast(Lifecycle.State.STARTED)) sendToPage("pause")
  }

  private fun showPip(on: Boolean) = sendToPage("pip", if (on) 1.0 else 0.0)

  override fun onDestroy() {
    if (current === this) current = null
    page = null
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
    private var current: MainActivity? = null

    /** Meneruskan tombol media atau keadaan PiP ke halaman (lihat android.svelte.ts). */
    fun sendToPage(action: String, value: Double = 0.0) {
      val page = current?.page ?: return
      page.post {
        page.evaluateJavascript(
          "window.dispatchEvent(new CustomEvent('ttk-player',{detail:{action:'$action',value:$value}}))",
          null
        )
      }
    }

    /**
     * Selama `on`, halaman dianggap tetap terlihat walau layar terkunci atau aplikasi
     * ditinggalkan, supaya WebView tidak menjeda videonya (lihat .cargo/config.toml).
     */
    fun holdPage(on: Boolean) {
      current?.page?.holdAwake(on)
    }

    @Synchronized
    fun takeSharedText(): String? {
      val text = sharedText
      sharedText = null
      return text
    }
  }
}
