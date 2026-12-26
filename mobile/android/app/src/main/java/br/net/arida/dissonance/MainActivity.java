package br.net.arida.dissonance;

import android.content.Intent;
import android.os.Build;
import android.os.Bundle;
import android.os.SystemClock;
import android.webkit.RenderProcessGoneDetail;
import android.webkit.WebView;
import com.getcapacitor.BridgeActivity;
import com.getcapacitor.WebViewListener;

public class MainActivity extends BridgeActivity {

    // Não recria em laço se o WebView morrer de novo logo em seguida.
    private static final long MIN_RECREATE_GAP_MS = 10_000;
    private static long lastRecreateAt = -MIN_RECREATE_GAP_MS;

    @Override
    public void onCreate(Bundle savedInstanceState) {
        // Antes do super: é aqui que o Capacitor lê a lista de plugins do app.
        registerPlugin(VoiceCallPlugin.class);
        registerPlugin(ScreenModePlugin.class);
        registerPlugin(CastPlugin.class);
        super.onCreate(savedInstanceState);

        if (getBridge() != null) {
            keepRendererAlive(getBridge().getWebView());
            getBridge().addWebViewListener(new WebViewListener() {
                @Override
                public void onPageStarted(WebView webView) {
                    // Uma página nova nunca tem chamada: se o serviço da chamada ainda está
                    // de pé (o site recarregou), a notificação "Em chamada" ficaria órfã.
                    stopVoiceService();
                }

                @Override
                public boolean onRenderProcessGone(WebView webView, RenderProcessGoneDetail detail) {
                    stopVoiceService();
                    return recoverFromDeadWebView();
                }
            });
        }
    }

    /**
     * O processo que desenha e executa o site (e a chamada, o WebRTC) é o primeiro que o
     * Android mata quando falta memória e o app está em segundo plano. Marcá-lo como
     * importante, mesmo sem estar visível, o deixa entre os últimos a ir: é o que evita voltar
     * ao app e encontrar a tela branca recarregando.
     */
    private void keepRendererAlive(WebView webView) {
        if (webView == null || Build.VERSION.SDK_INT < 26) return;
        webView.setRendererPriorityPolicy(WebView.RENDERER_PRIORITY_IMPORTANT, false);
    }

    private void stopVoiceService() {
        stopService(new Intent(this, VoiceCallService.class));
    }

    /**
     * O Android encerra o processo do WebView para liberar memória quando o app fica em
     * segundo plano. Se o app não tratar isso, o sistema derruba o app inteiro e o usuário
     * volta para uma tela branca e um recarregamento completo. Tratando: recria só a tela,
     * com um WebView novo. Devolve true quando tratou.
     */
    private boolean recoverFromDeadWebView() {
        long now = SystemClock.elapsedRealtime();
        if (now - lastRecreateAt < MIN_RECREATE_GAP_MS) return false;
        lastRecreateAt = now;
        runOnUiThread(this::recreate);
        return true;
    }
}
