package br.net.arida.dissonance;

import android.content.Context;
import android.content.SharedPreferences;
import com.google.android.gms.cast.CastMediaControlIntent;
import com.google.android.gms.cast.framework.CastOptions;
import com.google.android.gms.cast.framework.OptionsProvider;
import com.google.android.gms.cast.framework.SessionProvider;
import java.util.List;

/**
 * Configuração do Google Cast, lida pelo SDK uma vez, quando o {@code CastContext} nasce.
 *
 * O Application ID do Receiver vem do servidor ({@code /api/screen-cast/config}), não do APK:
 * o {@link CastPlugin} o grava aqui e o aplica com {@code setReceiverApplicationId}. O último
 * recebido fica salvo, para o SDK retomar a sessão com a TV certa se o app reabrir.
 */
public class CastOptionsProvider implements OptionsProvider {

    private static final String PREFS = "cast";
    private static final String KEY_APPLICATION_ID = "applicationId";

    static String savedApplicationId(Context context) {
        return context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
            .getString(KEY_APPLICATION_ID, CastMediaControlIntent.DEFAULT_MEDIA_RECEIVER_APPLICATION_ID);
    }

    static void saveApplicationId(Context context, String applicationId) {
        SharedPreferences prefs = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE);
        prefs.edit().putString(KEY_APPLICATION_ID, applicationId).apply();
    }

    @Override
    public CastOptions getCastOptions(Context context) {
        return new CastOptions.Builder()
            // A TV entra na call sozinha (pelo LiveKit): nenhuma mídia passa pelo Cast, então o SDK
            // não mostra notificação nem controles de mídia.
            .setReceiverApplicationId(savedApplicationId(context))
            .build();
    }

    @Override
    public List<SessionProvider> getAdditionalSessionProviders(Context context) {
        return null;
    }
}
