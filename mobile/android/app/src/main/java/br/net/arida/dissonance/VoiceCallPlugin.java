package br.net.arida.dissonance;

import android.Manifest;
import android.app.Activity;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.pm.PackageManager;
import android.net.Uri;
import android.os.PowerManager;
import android.provider.Settings;
import androidx.core.content.ContextCompat;
import com.getcapacitor.JSObject;
import com.getcapacitor.Plugin;
import com.getcapacitor.PluginCall;
import com.getcapacitor.PluginMethod;
import com.getcapacitor.annotation.CapacitorPlugin;

/**
 * Ponte entre o site e o {@link VoiceCallService}: o site avisa quando uma chamada de voz
 * começa e termina, e o serviço mantém o app vivo (com o microfone) em segundo plano.
 */
@CapacitorPlugin(name = "VoiceCall")
public class VoiceCallPlugin extends Plugin {

    private static final String PREFS = "voice_call";
    private static final String KEY_ASKED_BATTERY = "askedBatteryExemption";

    @PluginMethod
    public void start(PluginCall call) {
        // Um serviço de microfone em primeiro plano só pode começar com a permissão já dada:
        // sem ela o Android derruba o app. Sem permissão a chamada segue, só sem o serviço.
        if (ContextCompat.checkSelfPermission(getContext(), Manifest.permission.RECORD_AUDIO) != PackageManager.PERMISSION_GRANTED) {
            call.reject("Sem permissão de microfone");
            return;
        }
        String channelName = call.getString("channelName", "");
        Intent intent = new Intent(getContext(), VoiceCallService.class);
        intent.putExtra(VoiceCallService.EXTRA_CHANNEL_NAME, channelName);
        try {
            ContextCompat.startForegroundService(getContext(), intent);
            call.resolve(new JSObject());
        } catch (RuntimeException e) {
            // Ex.: Android 12+ não deixa iniciar um serviço em primeiro plano vindo do fundo.
            call.reject("Não foi possível iniciar o serviço da chamada");
            return;
        }
        // Só depois do serviço de pé: o diálogo do sistema pausa a tela, e o serviço já segura o microfone.
        askBatteryExemptionOnce();
    }

    @PluginMethod
    public void stop(PluginCall call) {
        getContext().stopService(new Intent(getContext(), VoiceCallService.class));
        call.resolve(new JSObject());
    }

    /**
     * O serviço em primeiro plano não impede que fabricantes com economia de bateria agressiva
     * (Xiaomi, Huawei, Samsung…) matem o app com a tela apagada. A isenção de otimização de
     * bateria impede. Pede uma única vez por instalação, com o diálogo do próprio sistema (já
     * traduzido); quem recusar pode mudar depois nas configurações do Android.
     */
    private void askBatteryExemptionOnce() {
        Activity activity = getActivity();
        if (activity == null) return;
        PowerManager power = activity.getSystemService(PowerManager.class);
        String pkg = activity.getPackageName();
        if (power == null || power.isIgnoringBatteryOptimizations(pkg)) return;

        SharedPreferences prefs = activity.getSharedPreferences(PREFS, Context.MODE_PRIVATE);
        if (prefs.getBoolean(KEY_ASKED_BATTERY, false)) return;
        prefs.edit().putBoolean(KEY_ASKED_BATTERY, true).apply();

        getBridge().executeOnMainThread(() -> {
            try {
                activity.startActivity(new Intent(Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS, Uri.parse("package:" + pkg)));
            } catch (RuntimeException e) {
                // Aparelho sem essa tela: a chamada segue só com o serviço.
            }
        });
    }
}
