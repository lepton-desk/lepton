# Lepton

Linux ve Windows için masaüstü uygulamaları geliştirin: arayüz bir web sayfası, gerisi
**Zig**. Sayfa, sistemde zaten bulunan web motorunda çalışır; uygulamanızla birlikte tarayıcı
dağıtılmaz. Sayfaya ihtiyacı olmayan bir uygulama, penceresini web motoru olmadan kendisi de
çizebilir.

[English](README.md) ·
[Site](https://lepton-desk.vercel.app/tr/) ·
[Başlangıç](https://lepton-desk.vercel.app/tr/docs/getting-started/) ·
[Belgeler](https://lepton-desk.vercel.app/tr/docs/configuration/) ·
[Sürümler](https://github.com/lepton-desk/lepton/releases)

> **Durum: beta.** Kararlı sürüm **0.1.8**, yalnızca Linux için. **0.1.9-beta.2** Windows
> desteğini ekler. 0.1.9'dan önceki son beta olan **0.1.9-beta.3** henüz npm'de değil; onunla
> gelecekler aşağıda *beta.3* diye işaretli.

## Başlangıç

Node 20 veya üstü ve [Zig](https://ziglang.org/download/) 0.16 gerekir (0.1.9-beta.2'den
itibaren 0.17 de olur). Linux'ta ayrıca WPE WebKit 2.54 veya üstü gerekir; Windows 10 ve 11,
WebView2 ile birlikte gelir.

```bash
npm create lepton-app@latest     # 0.1.8, Linux
npm create lepton-app@beta       # 0.1.9-beta.2, Linux ve Windows
```

Ardından yeni projenin içinde:

```bash
npm run lepton dev               # pencereyi açar; sayfadaki değişiklik hemen görünür
npm run lepton build             # yayın derlemesi
npm run lepton package           # kullanıcılara vereceğiniz dosyalar
```

`pnpm`, `yarn` ve `bun` da aynı şekilde çalışır. npm kullanıyorsanız seçeneklerden önce `--`
yazın (`npm run lepton -- package --verify`), çünkü npm seçenekleri kendine alır.

Bir şey eksikse `npx @lepton-desk/cli info` neyin eksik olduğunu ve nasıl kurulacağını söyler.
WPE WebKit 2.54'ün bulunduğu Linux dağıtımları
[Sistem gereksinimleri](https://lepton-desk.vercel.app/tr/docs/requirements/) sayfasında.

Şablonlar: vanilla, React, Vue, Svelte ve Solid; 0.1.9 ile birlikte Preact, Lit, Astro, Next.js
ve Angular. Hepsinin TypeScript sürümü var. 0.1.9'dan itibaren Angular dışındakilerin
JavaScript sürümü de var (0.1.8'de yalnızca vanilla ve React'in). 0.1.9 ile gelen `leptos-rs`
Rust ile yazılmış bir sayfadır; ayrıca Rust ve [Trunk](https://github.com/trunk-rs/trunk) ister.

## Nasıl çalışır?

Komut, `src-lepton/main.zig` içindeki bir Zig fonksiyonudur:

```zig
fn appName(state: *AppState, _: []const u8, out: []u8) core.webviewRegistry.HandlerError!usize {
    if (state.product.len > out.len) return error.TooLarge;
    @memcpy(out[0..state.product.len], state.product);
    return state.product.len;
}
```

Aynı dosyada `app.name` adıyla kaydedilir. Sayfanın onu çağırmasına `lepton.config.json` izin
verir:

```json
{ "permissions": ["app.name", "window.close"] }
```

Sayfa da komutu bu adla çağırır:

```ts
import { invoke } from "@lepton-desk/api/core";

const name = new TextDecoder().decode(await invoke("app.name"));
```

- **İzinler açıkça verilir.** Sayfa yalnızca bu listedeki komutları çağırabilir. Listede var
  olmayan bir komut adı varsa derleme hata verir.
- **Adlar denetlenir.** Her derleme, komutlarınızın adlarını `src/lepton-commands.d.ts`
  dosyasına yazar; sayfadaki bir yazım yanlışı tür hatası olur.
- **Çağrılar ikilidir.** Sayfa ile çekirdek JSON değil, düzeni sabit ikili veri alıp verir.

Devamı: [komutlar ve olaylar](https://lepton-desk.vercel.app/tr/docs/commands/),
[yapılandırma](https://lepton-desk.vercel.app/tr/docs/configuration/),
[`@lepton-desk/api`](packages/api/README.md) (İngilizce).

## Neler sunar?

- **Eklentiler:** dosyalar, pano, sistem pencereleri (dosya açma ve kaydetme gibi) ve sistem
  bilgisi. Sayfa yalnızca izin verdiğiniz klasörlere ulaşır.
- **Kaydetme ve yeniden oynatma.** `lepton record` sayfanın yaptığı her çağrıyı ve yanıtını
  kaydeder; `lepton replay` bunları yeniden çalıştırıp neyin değiştiğini söyler. Böylece bir
  kullanıcının hata bildirimi teste dönüşür. Siz istemedikçe dosya içerikleri, dosya yolları
  ve pano kaydedilmez.
- **Değişikliklerinizi koruyan güncelleme.** `lepton update` projeyi yeni bir Lepton sürümüne
  geçirir, şablon dosyalarındaki yenilikleri sizin değişikliklerinizle birleştirir.
- **Masaüstü özellikleri:** bildirimler ve indirmeler; 0.1.9'dan itibaren ayrıca uygulamanın
  tek kopya çalışması, uygulamanızı açan bağlantılar, kendi başlık çubuğunuz ve sistem
  menüleri.
- **Tauri® veya Wails'ten geçiş.** `lepton migrate` geçişin ne kadar iş olduğunu raporlar.
  `--into` ile yeni projeyi de kurar: sayfayı kopyalar, her komut için boş bir Zig fonksiyonu
  yazar. *beta.3*
- **Simgeler.** `lepton icon`, paketlerin istediği bütün boyutları tek görselden çizer.
  *beta.3*

Bütün komutlar [CLI](https://lepton-desk.vercel.app/tr/docs/cli/) sayfasında.

## Platformlar

| | Linux | Windows 10 ve 11 *0.1.9* |
|---|---|---|
| Web motoru | WPE WebKit 2.54+ | WebView2 |
| Web motoru olmadan | OpenGL ES 3 veya işlemci | Vulkan, Direct3D 11, OpenGL 3.3 veya işlemci |
| Paketler | `.tar.gz`, `.deb`, Arch; AppImage *beta.3* | `.zip`, `.msi`; `setup.exe` *beta.3* |
| Kendi başlık çubuğunuz | WPE WebKit'te henüz yok | var |

- **Servo**, Linux'ta `--servo` ile WPE WebKit'in yerine geçebilir. Deneyseldir.
- **macOS ve mobil** desteklenmiyor.
- **Paketler henüz imzalı değil.** Bu yüzden Windows, kurulum dosyalarında SmartScreen uyarısı
  gösterir.
- **Bellek:** Windows test makinesinde küçük bir paketlenmiş uygulama, sayfası WebView2'deyken
  69 MB (7 süreç), web motoru olmadan 7 MB (1 süreç) kullandı.

Ayrıntılar: [paketleme](https://lepton-desk.vercel.app/tr/docs/packaging/),
[web özellikleri](https://lepton-desk.vercel.app/tr/docs/web-features/).

## Katkıda bulunma

Lepton'u kaynaktan derlemek ve depoda neyin nerede olduğunu görmek için
[`CONTRIBUTING.md`](CONTRIBUTING.md), bütün değişiklikler için [`CHANGELOG.md`](CHANGELOG.md)
dosyasına bakın (ikisi de İngilizce). Hataları ve sorularınızı
[Issues](https://github.com/lepton-desk/lepton/issues) sayfasına yazın; `lepton info` çıktısını
eklemeniz işimizi kolaylaştırır.

## Ad ve logo

Aşağıdaki lisanslar kodu kapsar, adı kapsamaz. **Lepton™** adını ve logosunu nasıl
kullanabileceğinizi [`TRADEMARK.tr.md`](TRADEMARK.tr.md) anlatır; "Lepton ile yapıldı" demek her
zaman serbesttir. TAURI, The Tauri Programme within the Commons Conservancy'nin markasıdır;
öteki adlar sahiplerine aittir.

## Lisans

MIT veya Apache-2.0, hangisini isterseniz: [LICENSE-MIT](LICENSE-MIT),
[LICENSE-APACHE](LICENSE-APACHE).
