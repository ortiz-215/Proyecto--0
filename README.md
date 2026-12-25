# REBORN SENS — Servidor de Keys + Panel de Admin

Servidor propio para **generar y validar keys** del external REBORN SENS, con panel web de administración.
Binario único estático (Linux x86_64, musl) — no necesita instalar nada.

## 1. Arrancar

```bash
# con el binario (recomendado)
ADMIN_PASSWORD="tu-clave-secreta" PORT=8080 ./start.sh

# o con Docker
docker build -t reborn-keys .
docker run -d -p 8080:8080 -e ADMIN_PASSWORD="tu-clave-secreta" -v $(pwd)/data:/data reborn-keys
```

Abre `http://TU_IP:8080/` → entra con la contraseña de admin (`ADMIN_PASSWORD`).

Variables:
| Variable | Default | Qué hace |
|---|---|---|
| `PORT` | 8080 | puerto HTTP |
| `DATA_DIR` | ./data | carpeta con `keys.json` y los parches |
| `ADMIN_PASSWORD` | cambia-esta-clave | contraseña del panel |

## 2. Panel de admin (http://TU_IP:8080/)

- Generar keys por lote (cantidad, plan `basic/pro/vip`, días de duración, usuario, nota)
- Ver todas las keys con usos, expiración y estado
- Copiar / revocar / reactivar / borrar
- Estadísticas: total, activas, verificaciones

Las keys se generan con el formato de la app: `SXNT-XXXX-XXXX-XXXX-XXXX-XXXX` y se guardan en `DATA_DIR/keys.json`.

## 3. API que usa la app

`POST /api/licenses/verify-by-key`
Header opcional: `X-Client-Token: matisantana1302`
Body: `{"key":"SXNT-...."}`

Respuesta válida:
```json
{"valid":true,"username":"...","expiryTimestamp":822448027.0,"tier":"vip","rawKey":"SXNT-...","rememberMe":true}
```
Respuesta inválida:
```json
{"valid":false,"reason":"not_found"}   // o "revoked" / "expired"
```

> `expiryTimestamp` va en segundos desde 2001-01-01 (fecha de referencia de Swift `Date`), que es lo que decodifica la app. Las keys con `días = 0` no expiran (se manda un valor enorme).

También sirve los parches:
- `GET /api/patches/catalog`
- `GET /api/patches/manifest`
- `GET /api/patches/files/<nombre>` (los `.3105` están en `data/patches/files/`)

## 4. Apuntar la IPA a tu servidor

```bash
python3 patch_ipa.py --in REBORN_SENS.ipa --out REBORN_SENS_mio.ipa --url https://mi-servidor.com
```

Eso reescribe la URL de verificación del binario (deja el POST normal, compatible con este servidor).
Si quieres un bypass total sin keys, usa `--static-url https://mi-servidor.com/verify.json` con un JSON siempre válido (la app hace GET).

La IPA resultante sale **sin firmar**: fírmala con Sideloadly / ESign / TrollStore antes de instalar.

## 5. Estructura

```
bin/zaka-rust-web     binario estático (x86_64 musl)
src/main.rs           código fuente
src/panel.html        panel de admin (embebido en el binario)
data/patches/         catálogo + manifest + .3105
patch_ipa.py          re-apunta la IPA a tu servidor
```
