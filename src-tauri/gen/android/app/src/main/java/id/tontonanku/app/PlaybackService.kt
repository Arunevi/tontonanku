package id.tontonanku.app

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.ServiceInfo
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.drawable.Icon
import android.media.AudioManager
import android.media.MediaMetadata
import android.media.session.MediaSession
import android.media.session.PlaybackState
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.PowerManager
import android.util.Log
import androidx.core.app.ServiceCompat
import androidx.core.content.ContextCompat

/** Keadaan pemutar di halaman web, dikirim setiap kali berubah. Waktu dalam milidetik. */
data class PlayerState(
  val playing: Boolean,
  val title: String,
  val artist: String,
  val artwork: String?,
  val position: Long,
  val duration: Long,
  val rate: Float,
  val hasNext: Boolean
)

/**
 * Video tetap diputar saat layar terkunci atau aplikasi lain dibuka, dengan tombol di notifikasi
 * dan layar kunci. Pemutarnya sendiri tetap <video> di WebView; layanan ini menahan aplikasi
 * tetap hidup dan meneruskan tombol media ke halaman.
 *
 * Android 17 membisukan suara dari latar kecuali ada foreground service yang dimulai saat
 * aplikasi masih terlihat, jadi layanan dimulai begitu video diputar, bukan saat layar mati.
 */
class PlaybackService : Service() {
  private val main = Handler(Looper.getMainLooper())
  private var session: MediaSession? = null
  private var wakeLock: PowerManager.WakeLock? = null
  private var artworkPath: String? = null
  private var artwork: Bitmap? = null
  private var released = true

  /** Dijeda terlalu lama: notifikasi ditutup dan aplikasi boleh tidur lagi. */
  private val idle = Runnable { finish() }

  /** Headset dicabut: jeda, supaya suaranya tidak tiba-tiba keluar dari speaker. */
  private val noisy = object : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
      if (state?.playing == true) MainActivity.sendToPage("pause")
    }
  }

  override fun onBind(intent: Intent?): IBinder? = null

  override fun onCreate() {
    super.onCreate()
    session = MediaSession(this, "TontonanKu").apply {
      setCallback(object : MediaSession.Callback() {
        override fun onPlay() = MainActivity.sendToPage("play")
        override fun onPause() = MainActivity.sendToPage("pause")
        override fun onSkipToNext() = MainActivity.sendToPage("next")
        override fun onRewind() = MainActivity.sendToPage("back")
        override fun onFastForward() = MainActivity.sendToPage("forward")
        override fun onSeekTo(pos: Long) = MainActivity.sendToPage("seek", pos / 1000.0)
        override fun onStop() = MainActivity.sendToPage("stop")
        override fun onCustomAction(action: String, extras: Bundle?) = MainActivity.sendToPage(action)
      }, main)
      setSessionActivity(openApp())
      isActive = true
    }
    ContextCompat.registerReceiver(
      this,
      noisy,
      IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY),
      ContextCompat.RECEIVER_NOT_EXPORTED
    )
  }

  override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
    // Tombol notifikasi (Android 12 ke bawah; versi baru memakai MediaSession langsung).
    val action = intent?.action
    if (action != null) {
      if (instance == null) stopSelf() else MainActivity.sendToPage(action)
      return START_NOT_STICKY
    }
    // startForeground wajib dipanggil setiap kali, juga bila pemutarnya keburu ditutup.
    try {
      val type = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK else 0
      ServiceCompat.startForeground(this, NOTIFICATION_ID, notification(), type)
    } catch (e: Exception) {
      Log.w(TAG, "layanan pemutar ditolak", e)
      released = false
      finish()
      return START_NOT_STICKY
    }
    if (state == null) {
      released = false
      finish()
      return START_NOT_STICKY
    }
    instance = this
    released = false
    refresh()
    return START_NOT_STICKY
  }

  /** Aplikasi digeser tutup dari daftar aplikasi: berhenti memutar. */
  override fun onTaskRemoved(rootIntent: Intent?) {
    MainActivity.sendToPage("pause")
    finish()
  }

  override fun onDestroy() {
    release()
    unregisterReceiver(noisy)
    session?.release()
    session = null
    super.onDestroy()
  }

  private fun finish() {
    release()
    ServiceCompat.stopForeground(this, ServiceCompat.STOP_FOREGROUND_REMOVE)
    stopSelf()
  }

  private fun release() {
    // Sekali saja: saat onDestroy tiba, layanan pengganti bisa sudah mulai.
    if (released) return
    released = true
    if (instance === this) instance = null
    starting = false
    main.removeCallbacks(idle)
    unlock()
    MainActivity.holdPage(false)
  }

  /** Menyamakan notifikasi, layar kunci, dan kunci CPU dengan keadaan pemutar. */
  private fun refresh() {
    val s = state ?: return
    val session = session ?: return
    loadArtwork(s.artwork)

    val metadata = MediaMetadata.Builder()
      .putString(MediaMetadata.METADATA_KEY_TITLE, s.title)
      .putString(MediaMetadata.METADATA_KEY_ARTIST, s.artist)
      .putLong(MediaMetadata.METADATA_KEY_DURATION, if (s.duration > 0) s.duration else -1L)
    artwork?.let { metadata.putBitmap(MediaMetadata.METADATA_KEY_ALBUM_ART, it) }
    session.setMetadata(metadata.build())

    var actions = PlaybackState.ACTION_PLAY or PlaybackState.ACTION_PAUSE or PlaybackState.ACTION_PLAY_PAUSE or
      PlaybackState.ACTION_SEEK_TO or PlaybackState.ACTION_REWIND or PlaybackState.ACTION_FAST_FORWARD or
      PlaybackState.ACTION_STOP
    if (s.hasNext) actions = actions or PlaybackState.ACTION_SKIP_TO_NEXT
    session.setPlaybackState(
      PlaybackState.Builder()
        .setActions(actions)
        .setState(
          if (s.playing) PlaybackState.STATE_PLAYING else PlaybackState.STATE_PAUSED,
          s.position,
          if (s.playing) s.rate else 0f
        )
        // Android 13+ menggambar tombol notifikasi dari sini.
        .addCustomAction("back", "Mundur 10 detik", android.R.drawable.ic_media_rew)
        .addCustomAction("forward", "Maju 10 detik", android.R.drawable.ic_media_ff)
        .build()
    )

    (getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager).notify(NOTIFICATION_ID, notification())

    main.removeCallbacks(idle)
    if (s.playing) {
      lock()
    } else {
      unlock()
      main.postDelayed(idle, IDLE_MS)
    }
  }

  private fun loadArtwork(path: String?) {
    if (path == artworkPath) return
    artworkPath = path
    artwork = null
    if (path == null) return
    Thread {
      val bitmap = try {
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeFile(path, bounds)
        var sample = 1
        while (bounds.outWidth / sample > 1024) sample *= 2
        BitmapFactory.decodeFile(path, BitmapFactory.Options().apply { inSampleSize = sample })
      } catch (e: Throwable) {
        Log.w(TAG, "gambar video tidak terbaca", e)
        null
      }
      main.post {
        if (bitmap != null && path == artworkPath && instance === this) {
          artwork = bitmap
          refresh()
        }
      }
    }.start()
  }

  private fun lock() {
    val lock = wakeLock ?: (getSystemService(Context.POWER_SERVICE) as PowerManager)
      .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "tontonanku:pemutar")
      .apply { setReferenceCounted(false) }
      .also { wakeLock = it }
    lock.acquire(MAX_LOCK_MS)
  }

  private fun unlock() {
    wakeLock?.let { if (it.isHeld) it.release() }
  }

  private fun openApp(): PendingIntent = PendingIntent.getActivity(
    this,
    0,
    Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),
    PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT
  )

  private fun button(action: String, label: String, icon: Int): Notification.Action {
    val intent = PendingIntent.getService(
      this,
      0,
      Intent(this, PlaybackService::class.java).setAction(action),
      PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT
    )
    return Notification.Action.Builder(Icon.createWithResource(this, icon), label, intent).build()
  }

  private fun notification(): Notification {
    val builder = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
      val manager = getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
      manager.createNotificationChannel(NotificationChannel(CHANNEL, "Pemutar video", NotificationManager.IMPORTANCE_LOW))
      Notification.Builder(this, CHANNEL)
    } else {
      @Suppress("DEPRECATION")
      Notification.Builder(this).setPriority(Notification.PRIORITY_LOW)
    }
    val s = state
    val playing = s?.playing == true
    val style = Notification.MediaStyle().setShowActionsInCompactView(0, 1, 2)
    session?.let { style.setMediaSession(it.sessionToken) }
    builder
      .setSmallIcon(android.R.drawable.ic_media_play)
      .setContentTitle(s?.title ?: "TontonanKu")
      .setContentText(s?.artist.orEmpty())
      .setContentIntent(openApp())
      .setVisibility(Notification.VISIBILITY_PUBLIC)
      .setCategory(Notification.CATEGORY_TRANSPORT)
      .setOngoing(playing)
      .setOnlyAlertOnce(true)
      .setShowWhen(false)
      .setStyle(style)
      .addAction(button("back", "Mundur 10 detik", android.R.drawable.ic_media_rew))
      .addAction(
        if (playing) button("pause", "Jeda", android.R.drawable.ic_media_pause)
        else button("play", "Putar", android.R.drawable.ic_media_play)
      )
      .addAction(button("forward", "Maju 10 detik", android.R.drawable.ic_media_ff))
    if (s?.hasNext == true) builder.addAction(button("next", "Berikutnya", android.R.drawable.ic_media_next))
    artwork?.let { builder.setLargeIcon(it) }
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
      builder.setForegroundServiceBehavior(Notification.FOREGROUND_SERVICE_IMMEDIATE)
    }
    return builder.build()
  }

  companion object {
    private const val TAG = "TontonanKu"
    private const val CHANNEL = "pemutar"
    private const val NOTIFICATION_ID = 2
    private const val IDLE_MS = 10 * 60 * 1000L
    private const val MAX_LOCK_MS = 6 * 60 * 60 * 1000L

    private var instance: PlaybackService? = null
    private var starting = false
    private var state: PlayerState? = null

    /** Keadaan pemutar berubah; `null` = pemutar ditutup. Dipanggil di thread utama. */
    fun update(context: Context, next: PlayerState?) {
      state = next
      val running = instance
      when {
        running != null -> if (next == null) running.finish() else running.refresh()
        // Layanan baru dimulai saat benar-benar memutar, dan hanya sekali.
        next != null && next.playing && !starting -> {
          starting = true
          MainActivity.holdPage(true)
          try {
            ContextCompat.startForegroundService(context, Intent(context, PlaybackService::class.java))
          } catch (e: Exception) {
            // Android 12+ menolak bila aplikasi sedang tidak terlihat.
            Log.w(TAG, "layanan pemutar tidak bisa dimulai", e)
            starting = false
            MainActivity.holdPage(false)
          }
        }
      }
    }
  }
}
