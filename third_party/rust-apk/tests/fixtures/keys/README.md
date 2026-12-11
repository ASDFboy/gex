# Test-only signing keys

These identities exist only to exercise the signing code. Never use them to
distribute an app.

| File | Contents |
| --- | --- |
| `debug.pem` | RSA 2048 key and certificate (public upstream xbuild test identity) |
| `rsa-4096.pem` | RSA 4096 key and certificate (signs with SHA-512) |
| `ec-p256.pem` | P-256 PKCS#8 key and certificate |
| `ec-p256-sec1.pem` | P-256 SEC1 (`EC PRIVATE KEY`) key and certificate |
| `ec-p256-encrypted.pem` | `ec-p256.pem` encrypted with PBES2, PBKDF2-HMAC-SHA1, and AES-256-CBC (password `test-only`) |
| `ec-p384.pem` | P-384 PKCS#8 key and certificate (signs with SHA-512) |
| `mismatched-cert.pem` | A certificate that does not match `debug.pem`'s key |
| `test-only.p12` | PKCS#12 keystore from `keytool` (RSA 2048, alias `postcard`, password `android-test`) |

The EC and RSA 4096 identities were generated with:

```sh
openssl ecparam -name prime256v1 -genkey -noout | openssl pkcs8 -topk8 -nocrypt > key.pem
openssl req -new -x509 -key key.pem -days 36500 -subj "/CN=apk-rs test only/O=apk-rs" > cert.pem
openssl req -x509 -newkey rsa:4096 -nodes -keyout key.pem -days 36500 -subj "/CN=apk-rs test only/O=apk-rs" > cert.pem
openssl pkcs8 -topk8 -v2 aes-256-cbc -passout pass:test-only -in key.pem   # encrypted variant
```
