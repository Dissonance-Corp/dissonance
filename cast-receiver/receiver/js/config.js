// Endereço do backend do Dissonance (origem, sem barra final). O Receiver NUNCA o recebe do
// Sender: um aparelho qualquer da rede poderia apontá-lo para outro servidor. Este arquivo é o
// único que muda por instalação; a imagem do Receiver o gera a partir de API_BASE (ver Dockerfile).
export var config = {
  apiBase: '',
}
