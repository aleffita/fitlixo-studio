# Security Policy

## fitlixo Self-Signed PKI & Master Certificate Rollout
`fitlixo-studio` releases are signed with the **fitlixo Code Signing** certificate, chained to **fitlixo Root CA** (`certs/fitlixo-root.cer`).

Every release publishes:
- `fitlixo-studio.exe` (Authenticode signed)
- `fitlixo-studio.ps1` (Authenticode signed)
- `SHA256SUMS.txt` (SHA-256 checksums for all artifacts)
- `fitlixo-root.cer` (Public Root CA)
- `fitlixo-master.json` (Master rollout manifest with root/leaf SHA-1 & SHA-256 thumbprints and `rollout_epoch`)

## Reporting a Vulnerability
Please open a private security advisory on GitHub or contact `me@aleffita.dev`.
