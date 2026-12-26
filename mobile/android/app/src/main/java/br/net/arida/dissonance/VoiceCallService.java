package br.net.arida.dissonance;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.Intent;
import android.content.pm.ServiceInfo;
import android.net.wifi.WifiManager;
import android.os.Build;
import android.os.IBinder;
import android.os.PowerManager;
import androidx.core.app.NotificationCompat;

/**
 * Serviço em primeiro plano que mantém uma chamada de voz viva com o app em segundo plano
 * ou a tela desligada, como o Discord. Enquanto ele roda, o Android não congela o app nem
 * corta o microfone, e a notificação fixa mostra que há uma chamada (tocar nela volta ao app).
 */
public class VoiceCallService extends Service {

    public static final String EXTRA_CHANNEL_NAME = "channelName";

    private static final String CHANNEL_ID = "voice_call";
    private static final int NOTIFICATION_ID = 4101;
    // Teto de segurança: se o site morrer sem avisar, o serviço não fica ligado para sempre.
    private static final long MAX_WAKE_MS = 12L * 60 * 60 * 1000;

    private PowerManager.WakeLock wakeLock;
    private WifiManager.WifiLock wifiLock;

    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        String channelName = intent != null ? intent.getStringExtra(EXTRA_CHANNEL_NAME) : null;
        createChannel();
        Notification notification = buildNotification(channelName);

        if (Build.VERSION.SDK_INT >= 29) {
            int types = ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE;
            startForeground(NOTIFICATION_ID, notification, types);
        } else {
            startForeground(NOTIFICATION_ID, notification);
        }
        acquireWakeLock();
        acquireWifiLock();
        // Se o Android matar o processo, não recria o serviço: a chamada já acabou junto.
        return START_NOT_STICKY;
    }

    /**
     * O usuário fechou o app pelos recentes: a tela e o WebView (onde a chamada roda) se
     * foram, então não sobra chamada para manter. Sem isso a notificação ficaria presa.
     */
    @Override
    public void onTaskRemoved(Intent rootIntent) {
        stopSelf();
        super.onTaskRemoved(rootIntent);
    }

    @Override
    public void onDestroy() {
        releaseWakeLock();
        releaseWifiLock();
        super.onDestroy();
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }

    private void createChannel() {
        if (Build.VERSION.SDK_INT < 26) return;
        NotificationManager manager = getSystemService(NotificationManager.class);
        if (manager.getNotificationChannel(CHANNEL_ID) != null) return;
        // Importância baixa: a notificação fica na barra, sem som nem banner.
        NotificationChannel channel = new NotificationChannel(
            CHANNEL_ID,
            "Chamada de voz",
            NotificationManager.IMPORTANCE_LOW
        );
        channel.setDescription("Aparece enquanto você está em uma chamada de voz");
        channel.setShowBadge(false);
        manager.createNotificationChannel(channel);
    }

    private Notification buildNotification(String channelName) {
        Intent open = new Intent(this, MainActivity.class);
        open.setFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP | Intent.FLAG_ACTIVITY_CLEAR_TOP);
        PendingIntent pending = PendingIntent.getActivity(
            this,
            0,
            open,
            PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT
        );
        String text = (channelName == null || channelName.isEmpty()) ? "Toque para voltar à chamada" : channelName;
        return new NotificationCompat.Builder(this, CHANNEL_ID)
            .setSmallIcon(R.mipmap.ic_launcher)
            .setContentTitle("Em chamada de voz")
            .setContentText(text)
            .setContentIntent(pending)
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setCategory(NotificationCompat.CATEGORY_CALL)
            .setVisibility(NotificationCompat.VISIBILITY_PUBLIC)
            .build();
    }

    private void acquireWakeLock() {
        if (wakeLock != null && wakeLock.isHeld()) return;
        PowerManager power = getSystemService(PowerManager.class);
        if (power == null) return;
        // Mantém a CPU ligada com a tela apagada, para o áudio da chamada não picotar.
        wakeLock = power.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "dissonance:voice-call");
        wakeLock.setReferenceCounted(false);
        wakeLock.acquire(MAX_WAKE_MS);
    }

    private void releaseWakeLock() {
        if (wakeLock != null && wakeLock.isHeld()) wakeLock.release();
        wakeLock = null;
    }

    // Com a tela apagada o Wi-Fi entra em economia e o áudio da chamada picota ou cai.
    // O lock pede ao sistema que o mantenha ativo enquanto a chamada dura.
    @SuppressWarnings("deprecation")
    private void acquireWifiLock() {
        if (wifiLock != null && wifiLock.isHeld()) return;
        try {
            WifiManager wifi = (WifiManager) getApplicationContext().getSystemService(WIFI_SERVICE);
            if (wifi == null) return;
            int mode = Build.VERSION.SDK_INT >= 29
                ? WifiManager.WIFI_MODE_FULL_LOW_LATENCY
                : WifiManager.WIFI_MODE_FULL_HIGH_PERF;
            wifiLock = wifi.createWifiLock(mode, "dissonance:voice-call");
            wifiLock.setReferenceCounted(false);
            wifiLock.acquire();
        } catch (RuntimeException e) {
            // Sem o lock a chamada segue, só mais sujeita à economia de energia do Wi-Fi.
            wifiLock = null;
        }
    }

    private void releaseWifiLock() {
        try {
            if (wifiLock != null && wifiLock.isHeld()) wifiLock.release();
        } catch (RuntimeException ignored) {
            // Já liberado pelo sistema.
        }
        wifiLock = null;
    }
}
