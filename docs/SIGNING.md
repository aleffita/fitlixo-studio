# fitlixo Self-Signed PKI & Master Rollout

`fitlixo-studio` signs all Windows releases with `CN=fitlixo Code Signing, O=fitlixo, C=BR` chained to `CN=fitlixo Root CA, O=fitlixo, C=BR` (`certs/fitlixo-root.cer`).
Verification checks both `SHA256SUMS.txt` and Authenticode signer thumbprint against `certs/fitlixo-master.json`.
