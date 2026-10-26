# Omtrix Dumper 0.4

Ferramenta separada do Omtrix, Windows x64, Rust. Sem crates externas, memflow,
plugins, scripts de build, rede, escrita remota ou alteração de privilégios.

## Escopo e limites

Extrai candidatos apenas para os globais e campos de schema usados pelo Omtrix.
O motor de leitura e busca é próprio. As assinaturas e layouts iniciais foram
adaptados de referências públicas a2x, com autorização do usuário e atribuição
em THIRD_PARTY_NOTICES.md. Não baixa atualizações automaticamente.

Versao 0.4: 28 campos. Substitui tres nomes legados pelo ponteiro e seis campos do servico AimPunch, alem de dois campos de sensibilidade do pawn. O candidato legado m_hPlayerPawnAlternativo foi removido
do consumidor e nao e mais exigido no relatorio.
m_boneArray e buscado por uma heuristica limitada, nunca preenchido com 0x80.
Primeiro calibra entidades por ida/volta entre controller e pawn, usando apenas
m_hPlayerPawn e m_hPawnBase. Examina ate 8 jogadores vivos, candidatos alinhados
nos primeiros 512 bytes relativos a m_modelState e valida CTransform de 32 bytes.
Exige ao menos 3 jogadores com poses consistentes em 3 instantes (250 ms entre
amostras), quaternion plausivel, segmentos anatomicos dentro dos limites e movimento.
Candidato ausente ou ambiguo continua null; nenhuma reserva silenciosa.
A busca nao prova a identidade semantica do campo. approved_for_import permanece
false mesmo em descoberta completa. Confirmacao no jogo ainda e necessaria.
A janela limitada, o rig e as assinaturas podem precisar de revisao em novas builds.

## Uso

Entre vivo numa partida com pelo menos 3 jogadores vivos e movimento (por exemplo, partida local com bots). No terminal da pasta do projeto, execute:
    .\target\release\omtrix-dumper.exe

Opcional:
    .\target\release\omtrix-dumper.exe --output C:\Pasta\Relatorios

O programa abre somente cs2.exe e rejeita múltiplas instâncias.
Não pede elevação nem tenta alterar permissões. Se o acesso for recusado, informa o erro.
Gera uma subpasta exclusiva por execução com report.json e report.txt. A pasta padrão é `output` ao lado do executável (normalmente `target\release\output`), independentemente da pasta atual do terminal. `--output PASTA` continua disponível para escolher outro destino explicitamente. Relatórios antigos em outras pastas são preservados.
Não substitui configurações do Omtrix, não publica no servidor, não lê licenças.
Não importa automaticamente os resultados. Leia complete e approved_for_import.

Saídas: 0 = descoberta completa (não significa aprovação funcional);
2 = parcial; 1 = erro operacional. Campo de ossos pode ficar ausente quando a coleta nao satisfaz os criterios.
Se usar duplo clique, o console fecha na saída: prefira terminal para ler erros.

## Compilação

Rust Windows x64 com ferramentas C++ e Windows SDK:
    cargo build --release --offline

Sem dependências externas; Cargo.lock deve ser preservado.
Não executar testes ou extrator automaticamente em um script de compilação.

## Arquitetura

- memory.rs: FFI Win32, RAII, enumeração, leitura exata e snapshot de páginas.
- discover.rs: busca apenas em seções executáveis, resolução RIP, schema por classe.
- bones.rs: calibracao reciproca, busca limitada e validacao temporal dos ossos.
- main.rs: argumentos, consistência de módulos e relatórios JSON/texto.

Somente OpenProcess(READ | QUERY_INFORMATION). Não há WriteProcessMemory,
SendInput, SeDebugPrivilege, shell, HTTP ou carregamento de plugins.
Blocos unsafe são limitados às chamadas Win32 e estruturas inicializadas a zero.
Ausência de escrita reduz capacidades; não garante ausência de bugs ou imunidade
a mudanças de memória durante a leitura. Snapshot por páginas não é atômico.
Não há garantia de compatibilidade com mecanismos de proteção do jogo.

## Manutenção

Revise assinaturas e layouts em discover.rs quando houver falhas. Nunca substitua
um campo ausente por um valor antigo silenciosamente. Não reduza critérios de
unicidade para obter um relatório aparentemente completo.
A identidade de cada campo de schema inclui classe, para evitar campos homônimos.

## Servico AimPunch (0.4)

Perfil: `omtrix-aimpunch-service-v4`; formato JSON continua 1.
Os nomes antigos m_aimPunchAngle, m_aimPunchAngleVel e m_aimPunchCache nao fazem
parte deste perfil. Relatorios anteriores permanecem preservados; nao existem
aliases entre esses nomes e os novos angulos base.

Busca por nome exato e schema (sem offsets fixos):
- C_CSPlayerPawn::m_pAimPunchServices.
- CCSPlayer_AimPunchServices::m_predictableBaseTick.
- CCSPlayer_AimPunchServices::m_predictableBaseTickInterpAmount.
- CCSPlayer_AimPunchServices::m_predictableBaseAngle.
- CCSPlayer_AimPunchServices::m_predictableBaseAngleVel.
- CCSPlayer_AimPunchServices::m_unpredictableBaseTick.
- CCSPlayer_AimPunchServices::m_unpredictableBaseAngle.
- C_BasePlayerPawn::m_flMouseSensitivity e m_flFOVSensitivityAdjust.

O ponteiro m_pAimPunchServices e relativo ao pawn. Os campos do servico sao
relativos ao objeto apontado. O dumper descobre deslocamentos, mas nao calcula
compensacao nem verifica a composicao temporal dos angulos durante rajadas.
Encontrar os campos nao significa No-Recoil funcional. Campos ausentes ou
ambiguos continuam null; approved_for_import permanece false.

Referencia de nomes, nunca usada como fallback em execucao:
https://github.com/sezzyaep/CS2-OFFSETS/blob/4177b2cd480def6e1f3329ec8a6f3ea692a78b70/client_dll.json

## Sensibilidade

`dwSensitivity` resolve por assinatura o slot do ponteiro da cvar em client.dll.
`dwSensitivity_sensitivity` usa o layout de referencia 0x58, relatado somente
quando a amostra float32 e finita e esta em 0.001..100. Esse deslocamento nao e
uma descoberta por schema; uma amostra plausivel nao confirma sua identidade.
O campo `method` identifica `layout_cvar_referencia` e `detail` inclui a amostra.

## Verificacao local

```powershell
cargo test --offline
```

Os tres testes locais verificam a resolucao RIP da sensibilidade, a rejeicao de
assinaturas ambiguas ou ilegíveis e os limites das amostras de sensibilidade.
Eles nao abrem o jogo nem leem processos. A compilacao nao executa o extrator.
A validacao funcional dentro do jogo continua necessaria.
