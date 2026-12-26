import type { CapacitorConfig } from '@capacitor/cli'

// O app é só uma casca: carrega o site hospedado. Para apontar para outro
// servidor, mude DISSONANCE_URL ao rodar `npx cap sync`.
const url = process.env.DISSONANCE_URL ?? 'https://www.dissonance.com.br/app/'

const config: CapacitorConfig = {
  appId: 'br.net.arida.dissonance',
  appName: 'Dissonance',
  webDir: 'www',
  server: {
    url,
    cleartext: false,
    // Só o próprio site abre dentro do app; qualquer outro link vai para o navegador.
    allowNavigation: [new URL(url).host],
    errorPath: 'offline.html',
  },
  // Mesma cor de fundo do app: sem isso o WebView mostra branco enquanto a página carrega
  // (ao abrir ou ao voltar do segundo plano).
  backgroundColor: '#1B1C20',
  android: {
    allowMixedContent: false,
  },
  ios: {
    contentInset: 'never',
  },
}

export default config
