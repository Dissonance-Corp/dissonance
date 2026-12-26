package br.net.arida.dissonance;

import android.app.Activity;
import android.content.pm.ActivityInfo;
import android.view.Window;
import androidx.activity.ComponentActivity;
import androidx.activity.OnBackPressedCallback;
import androidx.core.view.WindowCompat;
import androidx.core.view.WindowInsetsCompat;
import androidx.core.view.WindowInsetsControllerCompat;
import com.getcapacitor.JSObject;
import com.getcapacitor.Plugin;
import com.getcapacitor.PluginCall;
import com.getcapacitor.PluginMethod;
import com.getcapacitor.annotation.CapacitorPlugin;

/**
 * Tela cheia de verdade para assistir uma transmissão: esconde as barras do sistema e, se
 * pedido, gira para paisagem.
 *
 * Existe porque o WebView do Capacitor descarta o pedido de tela cheia do site
 * (`requestFullscreen` não faz nada no app). Ao sair, devolve as barras e a orientação que o
 * aparelho tinha antes. O botão voltar do Android também sai da tela cheia (e avisa o site
 * com o evento "exited").
 */
@CapacitorPlugin(name = "ScreenMode")
public class ScreenModePlugin extends Plugin {

    private boolean active = false;
    private int previousOrientation = ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED;
    private OnBackPressedCallback backCallback;

    /** `orientation`: "landscape" gira para paisagem; qualquer outro valor deixa o aparelho girar livre. */
    @PluginMethod
    public void enter(PluginCall call) {
        final boolean landscape = "landscape".equals(call.getString("orientation", "auto"));
        getBridge().executeOnMainThread(() -> {
            Activity activity = getActivity();
            if (activity == null) {
                call.reject("Sem tela");
                return;
            }
            if (!active) {
                // Só guarda o estado original na primeira vez: entrar de novo não o sobrescreve.
                previousOrientation = activity.getRequestedOrientation();
                active = true;
                registerBackHandler(activity);
            }
            activity.setRequestedOrientation(
                landscape ? ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE : ActivityInfo.SCREEN_ORIENTATION_FULL_SENSOR
            );
            setImmersive(activity.getWindow(), true);
            call.resolve(new JSObject());
        });
    }

    @PluginMethod
    public void exit(PluginCall call) {
        getBridge().executeOnMainThread(() -> {
            leave();
            call.resolve(new JSObject());
        });
    }

    @Override
    protected void handleOnDestroy() {
        // A Activity vai embora: não deixa o callback do botão voltar nem a orientação presos.
        if (active) leave();
        super.handleOnDestroy();
    }

    /** Devolve barras e orientação. Só roda na thread principal. */
    private void leave() {
        if (!active) return;
        active = false;
        if (backCallback != null) {
            backCallback.remove();
            backCallback = null;
        }
        Activity activity = getActivity();
        if (activity == null) return;
        setImmersive(activity.getWindow(), false);
        activity.setRequestedOrientation(previousOrientation);
    }

    private void registerBackHandler(Activity activity) {
        if (!(activity instanceof ComponentActivity)) return;
        backCallback = new OnBackPressedCallback(true) {
            @Override
            public void handleOnBackPressed() {
                leave();
                // O site também precisa sair do modo (voltar o layout e os controles).
                notifyListeners("exited", new JSObject());
            }
        };
        // O callback mais recente tem prioridade sobre o do plugin App (voltar de página).
        ((ComponentActivity) activity).getOnBackPressedDispatcher().addCallback(backCallback);
    }

    private void setImmersive(Window window, boolean on) {
        WindowInsetsControllerCompat controller = WindowCompat.getInsetsController(window, window.getDecorView());
        if (on) {
            controller.setSystemBarsBehavior(WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE);
            controller.hide(WindowInsetsCompat.Type.systemBars());
        } else {
            controller.show(WindowInsetsCompat.Type.systemBars());
        }
    }
}
