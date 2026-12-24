package id.tontonanku.app

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.net.wifi.WifiManager
import android.os.Build
import android.os.IBinder
import android.os.PowerManager
import android.util.Log
import androidx.core.app.NotificationCompat
import androidx.core.app.ServiceCompat
import androidx.core.content.ContextCompat

/**
 * Menahan aplikasi tetap hidup selama ada unduhan atau kiriman, supaya tidak berhenti saat
 * layar mati atau aplikasi lain dibuka. Unduhannya sendiri dijalankan kode Rust; layanan ini
 * hanya notifikasi beserta kunci CPU dan Wi-Fi.
 */
class DownloadService : Service() {
  private var wakeLock: PowerManager.WakeLock? = null
  private var wifiLock: WifiManager.WifiLock? = null

  override fun onBind(intent: Intent?): IBinder? = null

  override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
    // startForeground wajib dipanggil setiap kali, juga bila pekerjaannya keburu selesai.
    try {
      val type = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC else 0
      ServiceCompat.startForeground(this, NOTIFICATION_ID, build(this), type)
    } catch (e: Exception) {
      Log.w(TAG, "layanan latar ditolak", e)
      stopSelf()
      return START_NOT_STICKY
    }
    if (!wanted) {
      finish()
      return START_NOT_STICKY
    }
    running = true
    lock()
    return START_NOT_STICKY
  }

  /** Android 15+ membatasi layanan unduhan sekitar 6 jam per hari saat aplikasi di latar. */
  override fun onTimeout(startId: Int, fgsType: Int) {
    Log.w(TAG, "batas waktu layanan latar tercapai")
    finish()
  }

  /** Aplikasi digeser tutup dari daftar aplikasi: unduhannya ikut berhenti. */
  override fun onTaskRemoved(rootIntent: Intent?) {
    finish()
  }

  override fun onDestroy() {
    running = false
    unlock()
    super.onDestroy()
  }

  private fun finish() {
    running = false
    unlock()
    ServiceCompat.stopForeground(this, ServiceCompat.STOP_FOREGROUND_REMOVE)
    stopSelf()
  }

  private fun lock() {
    if (wakeLock == null) {
      val power = getSystemService(Context.POWER_SERVICE) as PowerManager
      wakeLock = power.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "tontonanku:unduhan").apply {
        setReferenceCounted(false)
        acquire(MAX_LOCK_MS)
      }
    }
    if (wifiLock == null) {
      val wifi = applicationContext.getSystemService(Context.WIFI_SERVICE) as WifiManager
      @Suppress("DEPRECATION")
      wifiLock = wifi.createWifiLock(WifiManager.WIFI_MODE_FULL_HIGH_PERF, "tontonanku:unduhan").apply {
        setReferenceCounted(false)
        acquire()
      }
    }
  }

  private fun unlock() {
    wakeLock?.let { if (it.isHeld) it.release() }
    wifiLock?.let { if (it.isHeld) it.release() }
    wakeLock = null
    wifiLock = null
  }

  companion object {
    private const val TAG = "TontonanKu"
    private const val CHANNEL = "unduhan"
    private const val NOTIFICATION_ID = 1
    private const val MAX_LOCK_MS = 6 * 60 * 60 * 1000L

    @Volatile private var running = false
    @Volatile private var wanted = false
    private var title = ""
    private var text = ""
    private var progress = -1

    /** Memulai layanan, atau cukup memperbarui notifikasinya bila sudah berjalan. */
    fun show(context: Context, title: String, text: String, progress: Int) {
      this.title = title
      this.text = text
      this.progress = progress
      wanted = true
      if (running) {
        val manager = context.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
        manager.notify(NOTIFICATION_ID, build(context))
      } else {
        ContextCompat.startForegroundService(context, Intent(context, DownloadService::class.java))
      }
    }

    fun stop(context: Context) {
      wanted = false
      if (running) context.stopService(Intent(context, DownloadService::class.java))
    }

    private fun build(context: Context): Notification {
      if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
        val manager = context.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
        // Penting rendah: tampil di panel notifikasi tanpa bunyi atau getar.
        manager.createNotificationChannel(NotificationChannel(CHANNEL, "Unduhan", NotificationManager.IMPORTANCE_LOW))
      }
      val open = PendingIntent.getActivity(
        context,
        0,
        Intent(context, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),
        PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT
      )
      return NotificationCompat.Builder(context, CHANNEL)
        .setSmallIcon(android.R.drawable.stat_sys_download)
        .setContentTitle(title)
        .setContentText(text)
        .setProgress(100, progress.coerceIn(0, 100), progress < 0)
        .setContentIntent(open)
        .setOngoing(true)
        .setOnlyAlertOnce(true)
        .setPriority(NotificationCompat.PRIORITY_LOW)
        .setCategory(NotificationCompat.CATEGORY_PROGRESS)
        .setForegroundServiceBehavior(NotificationCompat.FOREGROUND_SERVICE_IMMEDIATE)
        .build()
    }
  }
}
