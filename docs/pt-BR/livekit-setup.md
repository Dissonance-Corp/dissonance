# Configuração do LiveKit (Canais de Voz e Vídeo)

[English](../livekit-setup.md) · **Português (Brasil)**

O Dissonance utiliza o [LiveKit](https://livekit.io/) como servidor SFU (Selective Forwarding Unit) WebRTC open-source para transmissão de áudio, vídeo e compartilhamento de tela com baixa latência.

---

## 1. Arquitetura Local (Podman / Docker)

O LiveKit roda como um serviço conteinerizado no `compose.yaml`:

```yaml
livekit:
  image: docker.io/livekit/livekit-server:latest
  command: --config /etc/livekit.yaml
  ports:
    - "7880:7880"         # WebSocket / HTTP API
    - "7881:7881"         # WebRTC TCP fallback
    - "7882:7882/udp"     # WebRTC UDP (uma porta, multiplexada)
  volumes:
    - ./infra/livekit.yaml:/etc/livekit.yaml:ro
```

---

## 2. Configuração de Variáveis de Ambiente

No `.env`:

```bash
LIVEKIT_URL=http://localhost:7880
LIVEKIT_API_KEY=devkey
LIVEKIT_API_SECRET=secretsecretsecretsecretsecretsecret
```

---

## 3. Fluxo de Conexão em Canais de Voz

1. **Entrada no Canal:** O usuário clica em um canal do tipo `voice` no Discord/Dissonance.
2. **Geração do Token:** O frontend faz requisição `POST /api/channels/:id/voice/token` para o backend Phoenix.
3. **Validação:** O backend valida permissões do usuário no servidor e gera um JWT assinado com `LIVEKIT_API_SECRET` contendo as claims da sala (`room: channel_id`, identidade do usuário, permissões de publicação de áudio/vídeo).
4. **Conexão WebRTC:** O frontend inicializa `livekit-client` (`Room.connect(url, token)`), conectando microfone, câmera ou compartilhamento de tela.
5. **Presence & Mute State:** Estados de fala (speaking indicator), microfone mutado e ensurdecimento são sincronizados em tempo real via Phoenix Channel e LiveKit track events.

---

## 4. Requisitos para Produção (TURN / STUN)

Em ambiente de produção atrás de NAT restritivo ou firewall corporativo:
- É necessário configurar um servidor **STUN/TURN** (como coturn ou o serviço TURN do próprio LiveKit Cloud).
- Abrir as portas TCP `7880`, `7881` e UDP `7882` no firewall/security group do provedor de nuvem.

---

## 5. LiveKit no mesmo servidor, atrás do proxy HTTPS (produção)

É como o servidor oficial roda: o LiveKit do `compose.yaml` no mesmo host, sem domínio próprio.

- **Sinalização pelo domínio do site.** O proxy HTTPS manda `/rtc` (sinalização) e `/twirp` (API, usada pelo backend para moderar chamadas) para `127.0.0.1:7880`, e o resto para o frontend. Com Caddy:

  ```caddy
  www.seudominio.com {
  	@livekit path /rtc /rtc/* /twirp/*
  	handle @livekit {
  		reverse_proxy 127.0.0.1:7880
  	}
  	handle {
  		reverse_proxy 127.0.0.1:5173
  	}
  }
  ```

- **Variáveis** (`.env`):
  - `LIVEKIT_URL=wss://www.seudominio.com`: o endereço que os apps recebem; o backend chama a API no mesmo endereço (`https://…/twirp`).
  - `LIVEKIT_API_KEY` e `LIVEKIT_API_SECRET`: um par novo, só deste servidor (`openssl rand -hex 32` para o segredo, 32+ caracteres). O LiveKit recebe o mesmo par por `LIVEKIT_KEYS`.
  - `LIVEKIT_NODE_IP`: o IP público do servidor (vai nos candidatos ICE).
  - `PUBLISH_IP=127.0.0.1`: 4000 e 5173 só no próprio host.
  - `TRUST_PROXY=true`: o backend usa o IP do visitante que o proxy anexa em `X-Forwarded-For`.
- **Frontend.** O que escuta na `5173` é o build estático com Caddy (`compose.prod.yaml`, veja `deployment.md`), não o servidor Vite. Ele já repassa `/rtc` ao LiveKit; o `/rtc` do proxy acima é um atalho que pula esse salto. A raiz (`/`) é a página de apresentação com os downloads, servida pelo próprio frontend; o app fica em `/app/`. Não redirecione `/` para `/app/` no proxy, senão a apresentação some.
- **Rede do host.** O LiveKit roda com `network_mode: host` (`compose.yaml`). Atrás do NAT do Docker a mídia chegava ao container e o LiveKit não respondia (nenhuma chamada conectava). O backend chama a API por `LIVEKIT_API_URL=http://host.docker.internal:7880`.
- **Firewall** (UFW, que vale para o LiveKit por ele estar na rede do host): TCP `80`, `443`, `7881` e UDP `7882` abertas. A mídia vai direto ao IP, fora do proxy (WebRTC não passa por HTTP). A `7880` só precisa aceitar o próprio host e as redes do Docker (`ufw allow from 172.16.0.0/12 to any port 7880 proto tcp`).
- **Buffer UDP** (o LiveKit avisa no log): `net.core.rmem_max=5000000`, `net.core.rmem_default=5000000` e `net.core.wmem_max=5000000` num arquivo em `/etc/sysctl.d/`.
- **Redes que bloqueiam UDP** ainda conectam pela TCP `7881`. Redes que só deixam passar a 443 precisariam do TURN/TLS do LiveKit, que não está configurado.
