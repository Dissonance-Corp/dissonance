package br.net.arida.dissonance;

import android.app.Activity;
import android.content.Context;
import android.os.Handler;
import android.os.Looper;
import androidx.core.content.ContextCompat;
import androidx.mediarouter.app.MediaRouteChooserDialog;
import com.getcapacitor.JSObject;
import com.getcapacitor.Plugin;
import com.getcapacitor.PluginCall;
import com.getcapacitor.PluginMethod;
import com.getcapacitor.annotation.CapacitorPlugin;
import com.google.android.gms.cast.Cast;
import com.google.android.gms.cast.CastDevice;
import com.google.android.gms.cast.framework.CastContext;
import com.google.android.gms.cast.framework.CastSession;
import com.google.android.gms.cast.framework.CastState;
import com.google.android.gms.cast.framework.CastStateListener;
import com.google.android.gms.cast.framework.SessionManager;
import com.google.android.gms.cast.framework.SessionManagerListener;
import com.google.android.gms.common.ConnectionResult;
import com.google.android.gms.common.GoogleApiAvailability;
import java.util.regex.Pattern;
import org.json.JSONException;
import org.json.JSONObject;

/**
 * Cast da tela compartilhada de uma call para a TV, com o Cast SDK do Google (o do Chrome não
 * funciona dentro do WebView).
 *
 * O site fala com este plugin pelo {@code CapacitorCastSender} (frontend/src/lib/cast). A TV
 * escolhida no seletor do próprio Android recebe só o launch token, no namespace do Dissonance;
 * o Receiver entra na call pelo LiveKit sozinho (ver docs/cast.md). O plugin não aceita outro
 * namespace nem outra mensagem: o site não manda nada além disso para a TV.
 *
 * Toda chamada ao SDK roda na thread principal, como ele exige.
 */
@CapacitorPlugin(name = "Cast")
public class CastPlugin extends Plugin {

    /** O mesmo de cast-receiver/receiver/js/screencast.js. */
    static final String NAMESPACE = "urn:x-cast:com.dissonance.screencast";

    private static final Pattern APPLICATION_ID = Pattern.compile("^[0-9A-F]{8}$");
    private static final int MAX_LAUNCH_TOKEN_CHARS = 4096;
    /**
     * O seletor fecha antes de a sessão começar a abrir: se nada começou depois disso, a pessoa
     * desistiu. A espera cobre o intervalo entre escolher a TV e o SDK avisar que está conectando.
     */
    private static final long PICKER_GRACE_MS = 1500;

    private final Handler main = new Handler(Looper.getMainLooper());

    private CastContext castContext;
    private CastSession watchedSession;
    private boolean resumed = false;
    private boolean sessionStarting = false;
    private PluginCall pendingSession;
    private MediaRouteChooserDialog picker;

    private final CastStateListener castStateListener = state -> emitState();

    private final Cast.Listener castListener = new Cast.Listener() {
        @Override
        public void onVolumeChanged() {
            emitState();
        }
    };

    private final SessionManagerListener<CastSession> sessionListener = new SessionManagerListener<CastSession>() {
        @Override
        public void onSessionStarting(CastSession session) {
            sessionStarting = true;
            emitState();
        }

        @Override
        public void onSessionStarted(CastSession session, String sessionId) {
            sessionStarting = false;
            resumed = false;
            watch(session);
            resolvePending();
            emitState();
        }

        @Override
        public void onSessionStartFailed(CastSession session, int error) {
            sessionStarting = false;
            rejectPending("Não foi possível conectar à TV", "failed");
            emitState();
        }

        @Override
        public void onSessionEnding(CastSession session) {}

        @Override
        public void onSessionEnded(CastSession session, int error) {
            sessionStarting = false;
            resumed = false;
            watch(null);
            emitState();
        }

        @Override
        public void onSessionResuming(CastSession session, String sessionId) {}

        @Override
        public void onSessionResumed(CastSession session, boolean wasSuspended) {
            resumed = true;
            watch(session);
            resolvePending();
            emitState();
        }

        @Override
        public void onSessionResumeFailed(CastSession session, int error) {
            emitState();
        }

        @Override
        public void onSessionSuspended(CastSession session, int reason) {
            emitState();
        }
    };

    /**
     * Prepara o SDK com o Application ID do servidor. Resolve {@code {available}}: false sem
     * Google Play Services (ex.: aparelhos Huawei) ou com um ID inválido. Pode ser chamado de novo.
     */
    @PluginMethod
    public void initialize(PluginCall call) {
        String applicationId = call.getString("applicationId", "");
        if (applicationId == null || !APPLICATION_ID.matcher(applicationId).matches()) {
            call.resolve(available(false));
            return;
        }
        Context context = getContext();
        if (GoogleApiAvailability.getInstance().isGooglePlayServicesAvailable(context) != ConnectionResult.SUCCESS) {
            call.resolve(available(false));
            return;
        }
        CastOptionsProvider.saveApplicationId(context, applicationId);

        getBridge().executeOnMainThread(() -> {
            if (castContext != null) {
                apply(applicationId);
                call.resolve(available(true));
                return;
            }
            CastContext.getSharedInstance(context, ContextCompat.getMainExecutor(context))
                .addOnSuccessListener(ctx -> {
                    attach(ctx);
                    apply(applicationId);
                    call.resolve(available(true));
                })
                .addOnFailureListener(e -> call.resolve(available(false)));
        });
    }

    @PluginMethod
    public void getState(PluginCall call) {
        getBridge().executeOnMainThread(() -> call.resolve(state()));
    }

    /**
     * Abre o seletor de TVs do Android. Resolve com o estado quando a TV conecta; rejeita com o
     * código "cancelled" se a pessoa fechar o seletor, "failed" se a conexão falhar.
     */
    @PluginMethod
    public void requestSession(PluginCall call) {
        getBridge().executeOnMainThread(() -> {
            Activity activity = getActivity();
            if (castContext == null || activity == null) {
                call.reject("Cast indisponível", "unavailable");
                return;
            }
            if (currentSession() != null) {
                call.resolve(state());
                return;
            }
            rejectPending("Outro pedido de TV começou", "cancelled");
            pendingSession = call;
            sessionStarting = false;

            if (picker != null) picker.dismiss();
            picker = new MediaRouteChooserDialog(activity);
            picker.setRouteSelector(castContext.getMergedSelector());
            picker.setOnDismissListener(dialog -> {
                picker = null;
                main.postDelayed(() -> {
                    if (pendingSession == call && !sessionStarting && currentSession() == null) {
                        rejectPending("Seletor fechado", "cancelled");
                    }
                }, PICKER_GRACE_MS);
            });
            picker.show();
        });
    }

    /** Manda à TV o launch token (de uso único) para ela entrar na call. */
    @PluginMethod
    public void sendScreenCast(PluginCall call) {
        String launchToken = call.getString("launchToken", "");
        if (launchToken == null || launchToken.isEmpty() || launchToken.length() > MAX_LAUNCH_TOKEN_CHARS) {
            call.reject("Launch token inválido", "failed");
            return;
        }
        String message;
        try {
            message = new JSONObject().put("type", "launch").put("launchToken", launchToken).toString();
        } catch (JSONException e) {
            call.reject("Launch token inválido", "failed");
            return;
        }
        getBridge().executeOnMainThread(() -> {
            CastSession session = currentSession();
            if (session == null) {
                call.reject("Nenhuma TV conectada", "no_session");
                return;
            }
            session.sendMessage(NAMESPACE, message).setResultCallback(status -> {
                if (status.isSuccess()) call.resolve(new JSObject());
                else call.reject("A TV não recebeu o pedido", "failed");
            });
        });
    }

    @PluginMethod
    public void setVolume(PluginCall call) {
        Double level = call.getDouble("level");
        if (level == null || level.isNaN()) {
            call.reject("Volume inválido", "failed");
            return;
        }
        double clamped = Math.min(Math.max(level, 0), 1);
        withSession(call, session -> session.setVolume(clamped));
    }

    @PluginMethod
    public void setMuted(PluginCall call) {
        boolean muted = Boolean.TRUE.equals(call.getBoolean("muted", false));
        withSession(call, session -> session.setMute(muted));
    }

    /** {@code stopCasting}: também fecha o app do Dissonance na TV. */
    @PluginMethod
    public void endSession(PluginCall call) {
        boolean stopCasting = Boolean.TRUE.equals(call.getBoolean("stopCasting", true));
        getBridge().executeOnMainThread(() -> {
            if (castContext != null) castContext.getSessionManager().endCurrentSession(stopCasting);
            call.resolve(new JSObject());
        });
    }

    @Override
    protected void handleOnDestroy() {
        // A Activity vai embora; a sessão com a TV continua (o SDK a retoma quando o site voltar).
        if (picker != null) picker.dismiss();
        picker = null;
        rejectPending("Tela fechada", "cancelled");
        if (castContext != null) {
            castContext.removeCastStateListener(castStateListener);
            castContext.getSessionManager().removeSessionManagerListener(sessionListener, CastSession.class);
        }
        watch(null);
        castContext = null;
        super.handleOnDestroy();
    }

    // ---- internos (thread principal) -------------------------------------------------------

    private interface SessionAction {
        void run(CastSession session) throws Exception;
    }

    private void withSession(PluginCall call, SessionAction action) {
        getBridge().executeOnMainThread(() -> {
            CastSession session = currentSession();
            if (session == null) {
                call.reject("Nenhuma TV conectada", "no_session");
                return;
            }
            try {
                action.run(session);
                call.resolve(new JSObject());
            } catch (Exception e) {
                call.reject("A TV não respondeu", "failed");
            }
        });
    }

    private void attach(CastContext ctx) {
        castContext = ctx;
        ctx.addCastStateListener(castStateListener);
        SessionManager sessions = ctx.getSessionManager();
        sessions.addSessionManagerListener(sessionListener, CastSession.class);
        // O site recarregou com a TV já tocando: segue a sessão que o SDK manteve.
        CastSession current = sessions.getCurrentCastSession();
        if (current != null && current.isConnected()) {
            resumed = true;
            watch(current);
        }
    }

    /** Troca o Receiver só se mudou: trocar encerra a sessão que estiver aberta. */
    private void apply(String applicationId) {
        String current = castContext.getCastOptions().getReceiverApplicationId();
        if (!applicationId.equals(current)) castContext.setReceiverApplicationId(applicationId);
        emitState();
    }

    private CastSession currentSession() {
        if (castContext == null) return null;
        CastSession session = castContext.getSessionManager().getCurrentCastSession();
        return session != null && session.isConnected() ? session : null;
    }

    private void watch(CastSession session) {
        if (session == watchedSession) return;
        if (watchedSession != null) watchedSession.removeCastListener(castListener);
        if (session != null) session.addCastListener(castListener);
        watchedSession = session;
    }

    private void resolvePending() {
        if (pendingSession == null) return;
        PluginCall call = pendingSession;
        pendingSession = null;
        call.resolve(state());
    }

    private void rejectPending(String message, String code) {
        if (pendingSession == null) return;
        PluginCall call = pendingSession;
        pendingSession = null;
        call.reject(message, code);
    }

    private void emitState() {
        if (castContext == null) return;
        notifyListeners("state", state());
    }

    private JSObject state() {
        JSObject state = new JSObject();
        state.put("status", status());
        state.put("resumed", false);
        CastSession session = currentSession();
        if (session == null) return state;

        state.put("resumed", resumed);
        CastDevice device = session.getCastDevice();
        if (device != null && device.getFriendlyName() != null) state.put("deviceName", device.getFriendlyName());
        try {
            double volume = session.getVolume();
            if (!Double.isNaN(volume)) state.put("volume", volume);
            state.put("muted", session.isMute());
        } catch (IllegalStateException e) {
            // A TV ainda não informou o volume: sem controle de volume.
        }
        return state;
    }

    private String status() {
        if (castContext == null) return "unavailable";
        switch (castContext.getCastState()) {
            case CastState.NO_DEVICES_AVAILABLE:
                return "no_devices";
            case CastState.NOT_CONNECTED:
                return "ready";
            case CastState.CONNECTING:
                return "connecting";
            case CastState.CONNECTED:
                return currentSession() != null ? "connected" : "connecting";
            default:
                return "unavailable";
        }
    }

    private static JSObject available(boolean available) {
        JSObject result = new JSObject();
        result.put("available", available);
        return result;
    }
}
