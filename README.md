<div align="center">
  <img src="assets/netpulse_icon.png" alt="NetPulse Logo" width="96" />
  <h1>NetPulse</h1>
  <p><strong>Monitor de internet, perda de pacotes, ping competitivo (Gamers Club, CS2 e Valorant) e gerenciador de DNS em Rust.</strong></p>

  <p>
    <img src="https://img.shields.io/badge/Rust-1.80+-orange?style=flat-square&logo=rust" alt="Rust" />
    <img src="https://img.shields.io/badge/Platform-Windows%20%7C%20Linux%20%7C%20macOS-06b6d4?style=flat-square" alt="Platform" />
    <img src="https://img.shields.io/badge/License-MIT-10b981?style=flat-square" alt="License" />
  </p>

  <img src="assets/screenshot.png" alt="NetPulse Dashboard" width="900" />
</div>

---

## Download (Windows & Linux)

Acesse a aba **[Releases](https://github.com/victorfontenelle/netpulse/releases/latest)** do repositório e escolha a opção que preferir:

- **`NetPulse-Setup.exe`** *(Recomendado para Windows)* — Instalador rápido com atalho no Menu Iniciar, Área de Trabalho e desinstalador limpo.
- **`NetPulse.exe`** *(Portátil para Windows)* — Executável único sem instalação nem DLLs extras. Baixou, clicou, abriu.
- **`NetPulse-TUI.exe`** — Versão leve de terminal (TUI + CLI) para Windows.
- **`NetPulse-linux`** — Aplicativo desktop nativo para Linux x86_64.

> **Aviso do Windows SmartScreen:** por ser um projeto open-source sem certificado pago de assinatura digital, o Windows pode exibir a tela *"O Windows protegeu o computador"* na primeira execução. Basta clicar em **Mais informações → Executar assim mesmo**.

---

## Principais Recursos

### Monitoramento em Tempo Real (Visão Geral)
- **Gamers Club (SP):** mede latência e perda direto no endpoint oficial `teste.gamersclub.com.br`.
- **Counter-Strike 2 (Valve SDR São Paulo `gru`):** sincroniza automaticamente os IPs ativos dos relays de São Paulo via API pública da Valve (`GetSDRConfig`), com fallback imediato.
- **Valorant BR (São Paulo):** mede a rota até o datacenter de São Paulo (`sa-east-1`, já que a Riot bloqueia ICMP direto em `45.7.36.0/22`) + verificação TCP:443 do lobby BR (`glz-br-1.na.a.pvp.net`).
- **Google DNS (`8.8.8.8`), Cloudflare (`1.1.1.1`) e Roteador Local:** detecta automaticamente o gateway local para mostrar se o lag/loss está no Wi-Fi/roteador ou no provedor.
- **Score da Rede (0–100) + Gráfico Spline:** curva suavizada com linha tracejada da média, marcadores vermelhos de perda de pacote, tooltip interativo e pílulas de troca rápida (`GC`, `CS2`, `Valorant`, `1.1.1.1`, `Google DNS`, `Roteador`).
- **Servidores personalizados:** adicione qualquer IP de partida ou domínio (`host:porta` para teste TCP).
- **Mais servidores:** agora inclui **Faceit** (`api.faceit.com`), **Steam** (`steamcommunity.com`) e **Discord** (`gateway.discord.gg`).
- **Speedtest & Bufferbloat:** mede download, upload e o aumento de ping sob carga pela Cloudflare, com nota de `A+` a `F`.
- **Histórico por Horário + CSV:** grava automaticamente resumos por minuto, exibe gráfico 00h–23h e exporta CSV.
- **Modo Gamer & Uso de Banda:** otimizações de estabilidade no Windows com backup/restauração (UAC) + lista de processos usando a rede com botão para encerrar.
- **Comparador de Operadoras:** gera um cartão JSON (sem seu IP) para comparar pings e rotas lado a lado com amigos.
- **Diagnóstico de Rota (novo):** traceroute com análise em português (Wi-Fi/roteador, maior salto da operadora, distância física) e **comparador de ping com/sem Cloudflare WARP** (requer o WARP instalado).

### Teste Intensivo de Perda de Pacotes (Burst)
- Dispara rajadas rápidas de **15, 25 ou 50 pacotes** para revelar micro-perdas e spikes antes de puxar partida competitiva.
- Exibe linha do tempo pacote a pacote (OK, Spike ou Perda), índice de estabilidade (`0–100`) e veredito competitivo.

### Gerenciador & Benchmark Real de DNS (UDP:53)
- Testa a velocidade real de resposta via consultas **UDP porta 53** contra **Cloudflare**, **Google Public DNS**, **Quad9**, **Cloudflare Security**, **OpenDNS** e **AdGuard** — individualmente ou todos ao mesmo tempo.
- Seleciona a placa de rede (`Ethernet`, `Wi-Fi`, etc.), aplica o DNS em 1 clique, suporta **DNS personalizado**, restaura **Automático (DHCP)** e limpa o cache DNS do sistema.
- No **Windows**, solicita elevação **UAC** automaticamente caso o app não tenha sido aberto como Administrador.

---

## Compilar a partir do código-fonte

Pré-requisito: [Rust instalado](https://rustup.rs/).

```bash
# Clonar repositório
git clone https://github.com/victorfontenelle/netpulse.git
cd netpulse

# Compilar interface gráfica desktop
cargo build --release --bin netpulse-gui

# Compilar versão terminal (TUI + CLI)
cargo build --release --bin netpulse

# Rodar testes unitários
cargo test
```

### Modo CLI rápido (`netpulse` / `NetPulse-TUI.exe`)

```bash
netpulse --once -n 5          # Diagnóstico rápido no terminal
netpulse --once --json        # Saída estruturada em JSON
netpulse --dns-bench          # Benchmark real (UDP:53) dos DNS
netpulse --set-dns google     # Alterar DNS via linha de comando
netpulse --set-dns dhcp       # Restaurar DNS automático
```

## Licença

Distribuído sob a licença [MIT](LICENSE).
