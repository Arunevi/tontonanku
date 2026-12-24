package id.tontonanku.app

import android.Manifest
import android.annotation.SuppressLint
import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInfo
import android.content.pm.PackageManager
import android.graphics.Rect
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.Settings
import android.util.Log
import androidx.activity.result.ActivityResult
import androidx.core.content.FileProvider
import app.tauri.PermissionState
import app.tauri.annotation.ActivityCallback
import app.tauri.annotation.Command
import app.tauri.annotation.Permission
import app.tauri.annotation.PermissionCallback
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.io.File
import java.security.MessageDigest

/**
 * Hal-hal yang hanya bisa dilakukan lewat Android sendiri: membaca clipboard, memasang APK
 * pembaruan, izin menyimpan di folder Movies, memilih berkas cadangan, menerima tautan dari
 * menu Bagikan, notifikasi unduhan, izin jaringan lokal, dan pemutar di latar atau PiP.
 * Dipanggil dari Rust (`android.rs`).
 */
@TauriPlugin(
  permissions = [
    Permission(strings = [Manifest.permission.WRITE_EXTERNAL_STORAGE], alias = "storage"),
    Permission(strings = ["android.permission.POST_NOTIFICATIONS"], alias = "notifications"),
    Permission(strings = ["android.permission.ACCESS_LOCAL_NETWORK"], alias = "localNetwork")
  ]
)
class TtkPlugin(private val activity: Activity) : Plugin(activity) {

  // ---------- Clipboard ----------

  @Command
  fun readClipboard(invoke: Invoke) {
    val out = JSObject()
    try {
      val cm = activity.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
      val clip = cm.primaryClip
      val text = if (clip != null && clip.itemCount > 0) clip.getItemAt(0).coerceToText(activity)?.toString() else null
      out.put("text", text ?: "")
      invoke.resolve(out)
    } catch (e: Exception) {
      invoke.reject(e.message ?: "Clipboard tidak bisa dibaca")
    }
  }

  // ---------- Bagikan ke TontonanKu ----------

  /** Teks dari menu Bagikan aplikasi lain; hanya diberikan sekali. */
  @Command
  fun takeShared(invoke: Invoke) {
    val out = JSObject()
    out.put("text", MainActivity.takeSharedText() ?: "")
    invoke.resolve(out)
  }

  // ---------- Unduhan di latar ----------

  /** Memperbarui notifikasi unduhan. Layanan latar hidup selama `active`. */
  @Command
  fun downloadNotice(invoke: Invoke) {
    val args = invoke.getArgs()
    try {
      if (args.optBoolean("active", false)) {
        DownloadService.show(activity.applicationContext, args.getString("title"), args.getString("text"), args.optInt("progress", -1))
      } else {
        DownloadService.stop(activity.applicationContext)
      }
      invoke.resolve()
    } catch (e: Exception) {
      // Android 12+ menolak memulai layanan bila aplikasi sedang tidak terlihat.
      invoke.reject(e.message ?: "Layanan latar tidak bisa dimulai")
    }
  }

  @Command
  fun askNotifications(invoke: Invoke) {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU || getPermissionState("notifications") == PermissionState.GRANTED) {
      invoke.resolve()
    } else {
      requestPermissionForAlias("notifications", invoke, "notificationsPermission")
    }
  }

  @PermissionCallback
  fun notificationsPermission(invoke: Invoke) {
    invoke.resolve()
  }

  // ---------- Pemutar video ----------

  /** Keadaan pemutar untuk layar kunci, notifikasi, dan PiP. Menjawab apakah HP ini punya PiP. */
  @Command
  fun playerState(invoke: Invoke) {
    val args = invoke.getArgs()
    val active = args.optBoolean("active", false)
    val state = if (!active) null else PlayerState(
      playing = args.optBoolean("playing", false),
      title = args.getString("title", "") ?: "",
      artist = args.getString("artist", "") ?: "",
      artwork = args.getString("artwork", null),
      position = (args.optDouble("position", 0.0) * 1000).toLong(),
      duration = (args.optDouble("duration", 0.0) * 1000).toLong(),
      rate = args.optDouble("rate", 1.0).toFloat(),
      hasNext = args.optBoolean("hasNext", false)
    )
    val source = args.optJSONArray("rect")?.takeIf { it.length() == 4 }?.let {
      Rect(it.optInt(0), it.optInt(1), it.optInt(2), it.optInt(3))
    }
    activity.runOnUiThread {
      val main = activity as? MainActivity
      try {
        PlaybackService.update(activity.applicationContext, state)
        main?.setPip(active && args.optBoolean("autoPip", false), args.optInt("width", 0), args.optInt("height", 0), source)
      } catch (e: Exception) {
        Log.w(TAG, "keadaan pemutar gagal diteruskan", e)
      }
      val out = JSObject()
      out.put("pip", main?.pipSupported == true)
      invoke.resolve(out)
    }
  }

  @Command
  fun enterPip(invoke: Invoke) {
    activity.runOnUiThread {
      if ((activity as? MainActivity)?.enterPip() == true) invoke.resolve()
      else invoke.reject("Izinkan Picture in Picture untuk TontonanKu di Pengaturan HP, lalu coba lagi.")
    }
  }

  // ---------- Jaringan lokal ----------

  /** Izinnya baru ada di Android 17 (API 37); sebelumnya jaringan lokal selalu boleh. */
  private fun localNetworkGranted(): Boolean =
    Build.VERSION.SDK_INT < 37 || getPermissionState("localNetwork") == PermissionState.GRANTED

  @Command
  fun localNetworkState(invoke: Invoke) {
    val out = JSObject()
    out.put("granted", localNetworkGranted())
    invoke.resolve(out)
  }

  @Command
  fun requestLocalNetwork(invoke: Invoke) {
    if (localNetworkGranted()) {
      localNetworkState(invoke)
    } else {
      requestPermissionForAlias("localNetwork", invoke, "localNetworkPermission")
    }
  }

  @PermissionCallback
  fun localNetworkPermission(invoke: Invoke) {
    localNetworkState(invoke)
  }

  @Command
  fun openAppSettings(invoke: Invoke) {
    try {
      activity.startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, packageUri()))
      invoke.resolve()
    } catch (e: ActivityNotFoundException) {
      invoke.reject("Pengaturan aplikasi tidak bisa dibuka di HP ini.")
    }
  }

  // ---------- Pembaruan aplikasi ----------

  /**
   * Membuka pemasang paket Android untuk APK yang sudah diunduh. `state`:
   * "started" (pemasang terbuka), "denied" (izin memasang belum diberikan),
   * "signature" (kunci APK berbeda, jadi Android pasti menolaknya).
   */
  @Command
  fun installApk(invoke: Invoke) {
    val path = invoke.getArgs().getString("path", null)
    if (path == null || !File(path).isFile) {
      invoke.reject("Berkas pembaruan tidak ditemukan.")
      return
    }
    if (hasOtherSignature(path)) {
      resolveState(invoke, "signature")
      return
    }
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O && !activity.packageManager.canRequestPackageInstalls()) {
      val intent = Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, packageUri())
      try {
        startActivityForResult(invoke, intent, "installPermissionResult")
      } catch (e: ActivityNotFoundException) {
        resolveState(invoke, "denied")
      }
      return
    }
    launchInstaller(invoke, path)
  }

  @ActivityCallback
  fun installPermissionResult(invoke: Invoke, result: ActivityResult) {
    val path = invoke.getArgs().getString("path", null)
    if (path != null && Build.VERSION.SDK_INT >= Build.VERSION_CODES.O && activity.packageManager.canRequestPackageInstalls()) {
      launchInstaller(invoke, path)
    } else {
      resolveState(invoke, "denied")
    }
  }

  private fun launchInstaller(invoke: Invoke, path: String) {
    try {
      val uri = FileProvider.getUriForFile(activity, "${activity.packageName}.fileprovider", File(path))
      val intent = Intent(Intent.ACTION_VIEW)
      intent.setDataAndType(uri, "application/vnd.android.package-archive")
      intent.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
      activity.startActivity(intent)
      resolveState(invoke, "started")
    } catch (e: Exception) {
      Log.e(TAG, "pemasang gagal dibuka", e)
      invoke.reject(e.message ?: "Pemasang Android tidak bisa dibuka")
    }
  }

  /** `true` hanya bila kedua sidik jari terbaca dan memang berbeda. */
  private fun hasOtherSignature(path: String): Boolean {
    return try {
      val pm = activity.packageManager
      val own = signers { flags -> pm.getPackageInfo(activity.packageName, flags) }
      val other = signers { flags -> pm.getPackageArchiveInfo(path, flags) }
      own.isNotEmpty() && other.isNotEmpty() && own.intersect(other).isEmpty()
    } catch (e: Exception) {
      Log.w(TAG, "tanda tangan APK tidak terbaca", e)
      false
    }
  }

  @SuppressLint("PackageManagerGetSignatures")
  @Suppress("DEPRECATION")
  private fun signers(read: (Int) -> PackageInfo?): Set<String> {
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
      val signing = read(PackageManager.GET_SIGNING_CERTIFICATES)?.signingInfo
      val found = signing?.apkContentsSigners?.map { digest(it.toByteArray()) }?.toSet().orEmpty()
      if (found.isNotEmpty()) return found
    }
    return read(PackageManager.GET_SIGNATURES)?.signatures?.map { digest(it.toByteArray()) }?.toSet().orEmpty()
  }

  private fun digest(bytes: ByteArray): String =
    MessageDigest.getInstance("SHA-256").digest(bytes).joinToString("") { "%02x".format(it) }

  // ---------- Izin penyimpanan ----------

  /** Boleh menulis di folder Movies milik HP (tidak ikut terhapus saat aplikasi dicopot)? */
  private fun storageGranted(): Boolean =
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
      Environment.isExternalStorageManager()
    } else {
      getPermissionState("storage") == PermissionState.GRANTED
    }

  @Command
  fun storageState(invoke: Invoke) {
    val out = JSObject()
    out.put("granted", storageGranted())
    @Suppress("DEPRECATION")
    out.put("moviesDir", Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_MOVIES).absolutePath)
    invoke.resolve(out)
  }

  @Command
  fun requestStorage(invoke: Invoke) {
    if (storageGranted()) {
      storageState(invoke)
      return
    }
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
      try {
        startActivityForResult(invoke, Intent(Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION, packageUri()), "storageResult")
      } catch (e: ActivityNotFoundException) {
        try {
          startActivityForResult(invoke, Intent(Settings.ACTION_MANAGE_ALL_FILES_ACCESS_PERMISSION), "storageResult")
        } catch (e2: ActivityNotFoundException) {
          invoke.reject("Pengaturan izin berkas tidak ada di HP ini.")
        }
      }
    } else {
      requestPermissionForAlias("storage", invoke, "storagePermission")
    }
  }

  @ActivityCallback
  fun storageResult(invoke: Invoke, result: ActivityResult) {
    storageState(invoke)
  }

  @PermissionCallback
  fun storagePermission(invoke: Invoke) {
    storageState(invoke)
  }

  // ---------- Berkas cadangan ----------

  /** Menyalin berkas `path` ke tempat yang dipilih pengguna. */
  @Command
  fun saveDocument(invoke: Invoke) {
    val intent = Intent(Intent.ACTION_CREATE_DOCUMENT)
    intent.addCategory(Intent.CATEGORY_OPENABLE)
    intent.type = "application/json"
    intent.putExtra(Intent.EXTRA_TITLE, invoke.getArgs().getString("name"))
    openPicker(invoke, intent, "saveResult")
  }

  @ActivityCallback
  fun saveResult(invoke: Invoke, result: ActivityResult) {
    val uri = result.data?.data
    if (result.resultCode != Activity.RESULT_OK || uri == null) {
      resolveState(invoke, "canceled")
      return
    }
    copyInBackground(invoke) {
      val source = File(invoke.getArgs().getString("path"))
      val out = activity.contentResolver.openOutputStream(uri, "wt") ?: throw java.io.IOException("Berkas tidak bisa ditulis")
      out.use { o -> source.inputStream().use { it.copyTo(o) } }
    }
  }

  /** Menyalin berkas yang dipilih pengguna ke `path`. */
  @Command
  fun openDocument(invoke: Invoke) {
    val intent = Intent(Intent.ACTION_OPEN_DOCUMENT)
    intent.addCategory(Intent.CATEGORY_OPENABLE)
    // Banyak pengelola berkas tidak mengenali tipe JSON, jadi semua berkas ditampilkan.
    intent.type = "*/*"
    openPicker(invoke, intent, "openResult")
  }

  @ActivityCallback
  fun openResult(invoke: Invoke, result: ActivityResult) {
    val uri = result.data?.data
    if (result.resultCode != Activity.RESULT_OK || uri == null) {
      resolveState(invoke, "canceled")
      return
    }
    copyInBackground(invoke) {
      val target = File(invoke.getArgs().getString("path"))
      target.parentFile?.mkdirs()
      val input = activity.contentResolver.openInputStream(uri) ?: throw java.io.IOException("Berkas tidak bisa dibaca")
      input.use { i -> target.outputStream().use { i.copyTo(it) } }
    }
  }

  private fun openPicker(invoke: Invoke, intent: Intent, callback: String) {
    try {
      startActivityForResult(invoke, intent, callback)
    } catch (e: ActivityNotFoundException) {
      invoke.reject("Pemilih berkas tidak ada di HP ini.")
    }
  }

  private fun copyInBackground(invoke: Invoke, copy: () -> Unit) {
    Thread {
      try {
        copy()
        resolveState(invoke, "done")
      } catch (e: Exception) {
        Log.e(TAG, "berkas cadangan gagal disalin", e)
        invoke.reject(e.message ?: "Berkas gagal disalin")
      }
    }.start()
  }

  // ---------- Lain-lain ----------

  private fun packageUri(): Uri = Uri.parse("package:${activity.packageName}")

  private fun resolveState(invoke: Invoke, state: String) {
    val out = JSObject()
    out.put("state", state)
    invoke.resolve(out)
  }

  companion object {
    private const val TAG = "TontonanKu"
  }
}
