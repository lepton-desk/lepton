# `view`: pencerenin içinde ayrı bir web sayfası (0.2.0 tasarımı)

Tasarım, 2026-12-25. Kod yok, hiçbir şey ölçülmedi. "Kaynakta" diye geçenler başlık
dosyalarından ya da motorun kaynağından okundu.

## Ne ve neden

Uygulama kendi penceresinin bir bölümünde yabancı bir siteyi gösterebilsin: tarayıcı,
yardım sayfası, yan yana belge, ödeme sayfası. İlk kullanıcısı `examples/browser`.

OAuth girişi için değil: RFC 8252 sistem tarayıcısını ister, Google gömülü görünümde girişi
engeller. Onun yolu bugün de var: masaüstünün tarayıcısı ve `deepLinks`.

Bugün yolu yok. Lepton dış adresi bilerek masaüstünün tarayıcısına verir
(`features.zig` `onDecide`/`onResponse`, WebView2'de `add_NavigationStarting`), bu davranış
ana sayfa için değişmeyecek. `iframe` yetmez: birçok site `X-Frame-Options` ya da
`frame-ancestors` ile gömülmeyi reddeder.

Electron'daki karşılığı `WebContentsView`; eski adı `BrowserView`, Electron 47'de
kaldırılıyor. **`BrowserView` adını almıyoruz:** Electrobun aynı adı kullanıyor, internetteki
örnekler Electron'un eski API'sini anlatıyor, bizim API'miz sınıf değil modül. Sitenin
belgesinde "Electron'da `BrowserView`/`WebContentsView`" diye anılır ki arayan bulsun.

## API: `@lepton-desk/api/view`

```ts
import * as view from "@lepton-desk/api/view";

const id = await view.open({ url: "https://example.org", bounds });
await view.setBounds(id, { x: 0, y: 84, width: 1200, height: 716 });
await view.navigate(id, "https://ziglang.org");
await view.back(id); // forward, reload, stop
await view.show(id); // hide
await view.focus(id);
await view.close(id);

const stop = view.follow(id, element); // görünüm öğenin yerini ve boyutunu izler
const off = await view.onChanged((state) => { /* … */ });
```

- **`id`** çekirdeğin verdiği sayı; kapanan bir `id` yeniden kullanılmaz.
- **`bounds`** sayfanın CSS pikseli, sol üst köşesi sayfanınki. Ölçeği çekirdek uygular.
- **`follow`** saf SDK kodu (`dragRegion` gibi): `ResizeObserver` ve pencere boyutu
  olayıyla `setBounds` çağırır. Electron'un `setAutoResize`'ı kaldırınca açtığı boşluk bu.
- **`onChanged`** tek olay, `view.changed`: `{ id, url, title, loading, canGoBack,
  canGoForward }`. Parça parça olay yerine bütün durum; sayfa onu olduğu gibi çizer.
- **`onNewWindow`**, `view.new_window`: `{ id, url }`. Site yeni pencere isteyince çekirdek
  hiçbir şey açmaz, uygulama karar verir (tarayıcıda yeni sekme). Açılan görünümün
  `window.opener`'ı boştur: sonucu açan sayfaya `postMessage` ile dönen giriş pencereleri
  ilk sürümde çalışmaz.
- **`onFailed`**, `view.failed`: `{ id, url, reason }`; `dns`, `connection`,
  `certificate`, `origin` (izinli köken değil), `other`. **Sertifika hatasını geçmenin yolu yok.**

Kurallar:

- Ana sayfa yeniden yüklenince ya da pencere kapanınca bütün görünümler kapanır
  (Electron'da kapanmıyor, belleği uygulama topluyor).
- Yeni görünüm saydam değil, sistem temasına uygun düz renkle başlar.
- Olmayan `id`: `failed`. Desteklemeyen motor: `failed`. Yeni durum adı eklenmez, telin
  biçimi beta.3'te donuyor; bu yalnız yeni komut ve olay demek.

## Güvenlik

Görünümdeki sayfa düşman sayılır.

1. **Çekirdeğe yol yok.** Transport betiği ve çalıştırmanın anahtarı (`secret.zig`)
   görünüme yazılmaz; `lepton://` şeması ve istek süzgeci orada kayıtlı değildir.
   Adres `lepton://localhost/` ise `open`/`navigate` reddeder.
2. **Ayrı profil.** Çerez, depolama ve önbellek ana sayfanınkinden ayrı bir klasörde.
   `private: true` diske yazmaz.
3. **Yalnız `https:` ve `http:`.** `file:`, `javascript:`, `data:` ve özel şemalar yok;
   yönlendirme de aynı denetimden geçer.
4. **İki kilit.** `permissions` içinde `view.*` komutları ve `lepton.config.json`'da izinli
   kökenler; kökenler yoksa `open` reddedilir:

   ```json
   "view": { "origins": ["https://docs.example.com"] }
   ```

   Tarayıcı `["https:", "http:"]` yazar. Bir giriş ya tam köken ya yalnız şemadır; `*` yok.
   Alt alan adları tek tek yazılır: kural sonradan gevşetilebilir, sıkılaştırılamaz.
   Bağlantı, yönlendirme ve betik aynı denetimden geçer. İzinli olmayan adres yalnız
   **kullanıcı bağlantıya tıkladıysa** masaüstünün tarayıcısına gider; yönlendirme ve betik
   durdurulur (`view.failed`, `origin`), yoksa site istediği kadar tarayıcı penceresi açtırır.
5. **Kamera, mikrofon, konum, bildirim: hep ret.** Uygulamanın izni siteye geçmez. Siteye
   sormak ayrı bir iş, bu tasarımda yok.
6. **İndirme** varsayılan olarak iptal edilir; `lepton.config.json`'da `view.downloads: true`
   ile açılır ve bugünkü `download.*` olaylarıyla bildirilir.
7. **Adres çubuğu gerçeği söyler.** `url` motorun bildirdiği, yüklenmiş belgenin adresidir;
   yüklenmekte olanın değil. Yoksa site, başka bir adresin altında kendini gösterebilir.

## Motorlar

| Motor | Yol | Durum |
|---|---|---|
| **WebView2** | aynı pencerede ikinci controller (`popup.zig` ikinci pencerede yapıyor), `put_Bounds`; profil `CreateCoreWebView2ControllerWithOptions` + `put_ProfileName`, gizli için `put_IsInPrivateModeEnabled` | başlıkta var (`zig/webview2/WebView2.h`); **ilk hedef** |
| **WPE** | Lepton'ın kendi platformunda her görünüm bir alt yüzey (`docs/wpe-platform.md`); profil `webkit_network_session_new` | platformun 1–4. adımlarını bekler |
| **Servo** | — | `failed`; süreç yalıtımı kapalı geldiği sürece yabancı site açtırılmaz |
| **native** | — | `failed`; web motoru yok |

WPE'nin kendi Wayland platformu yetmiyor: üst pencere, eşlenmiş ilk görünümü tek "görünür
görünüm" sayıyor, girdi yalnız ona gidiyor (`WPEToplevelWayland.cpp`,
`wpeToplevelWaylandFindVisibleView`, 2.54). Araç çubuğu bir görünüm, site başka bir görünüm
olunca ikisi aynı anda olmuyor.

Bilinmesi gerekenler:

- **Üst üste binme:** görünüm sayfanın üstünde ayrı bir yüzeydir, sayfanın açılır menüsü ve
  iletişim kutusu altında kalır. Yol: `window.menu` (sistem menüsü) ya da `hide`.
- **Klavye:** odak görünümdeyken Ctrl+L sayfaya gelmez. WebView2'de
  `AcceleratorKeyPressed`; hangi tuşların uygulamaya döneceği `open`'da liste
  (`shortcuts: ["Ctrl+L", "Ctrl+T"]`), olay `view.shortcut`. Site bu tuşları göremez.
  Listeye yalnız Ctrl ya da Alt'lı birleşimler ve F tuşları girer; düz harf reddedilir, yoksa
  uygulama sitede yazılanı okuyabilir. Ctrl+Alt da reddedilir: AltGr odur, Türkçe klavyede
  `@` onunla yazılır.
- **Sürükleme bölgesi:** görünümün altında kalan çubuk pencereyi taşımamalı; Electron bunu
  Ekim'de düzeltti (electron/electron#54936). `dragRegion` için aynı durum denenecek.
- **Bellek:** en çok 64 görünüm, sonrası `failed`; sayı kaçak döngüye karşı, bellek hedefi
  değil. Uyutma (WebView2 `TrySuspend`) ilk sürümde yok; 2. adım görünüm başına belleği
  ölçer, gerekirse sonra eklenir.

## `examples/browser`

`examples/notes` gibi React ve TypeScript. Küçük tutulur: API'yi gösteren örnek, gerçek
tarayıcının yerine geçen bir ürün değil; README'si bunu ve parola girilmemesini söyler.

- **Var:** sekmeler, adres çubuğu, geri/ileri/yenile/durdur, yükleme göstergesi, hata
  sayfası, yeni pencere → yeni sekme, Ctrl+L / Ctrl+T / Ctrl+W, gizli sekme.
- **Yok:** eklenti, parola kaydı, geçmiş ve yer imi eşitleme, arama önerisi.
- **Adres çubuğu:** boşluksuz ve noktalı metin `https://` ile açılır; gerisi aramaya
  gider: DuckDuckGo, kaynakta tek sabit, değiştirmek bir satır.
- **Sekme:** bir `view`; etkin olmayan gizli. Sekme listesi sayfada, `view.changed` ile.
  Adresler `sessionStorage`'da durur; sayfa yenilenince (`lepton dev` dahil) örnek sekmeleri
  yeniden açar, gizli sekmeler hariç.

## Adımlar

Her adım ölçülerek biter. beta.3 çıkmadan kod yazılmaz. Sıra: güncelleyici, tepsi simgesi
ve genel kısayollar, sonra bu. 1–3. adımlar Lepton'ın WPE platformunu beklemez, 4. bekler;
o bitene kadar Linux'ta `view.open` `failed` verir ve belge bunu yazar.

1. **Çekirdek ve tel:** komutlar, olaylar, `view.origins` denetimi, SDK. Bitti: penceresiz
   testler; köken kuralı yönlendirmede ve büyük/küçük harfte de tutuyor.
2. **WebView2:** aç, yerleştir, gez, kapat. Bitti: CI'da ana sayfa ve site aynı pencerede;
   sitede `__lepton` tanımsız, `lepton://` isteği başarısız, çerezler ayrı; pencere kapanınca
   artık süreç yok.
3. **`examples/browser`** Windows'ta. Bitti: CI'da iki sekme, geri/ileri, yeni pencere, hata.
4. **WPE** Lepton'ın platformunda. Bitti: 2. adımın denetimleri Linux'ta.
5. **Site belgesi** (tr+en): `view`, güvenlik kuralları, Electron'dan geçenler için not.

## Kapanan sorular (2026-12-25)

- **`lepton dev`'de yenileme görünümleri korusun mu?** Hayır, dev ile paket aynı davranır.
  Sekmeleri geri getirmek sayfanın işi; örnek nasıl yapıldığını gösterir.
- **Alt alan adı kalıbı?** Hayır (Güvenlik 4).
- **Görünüm sınırı?** 64 (Motorlar, Bellek).
- **Arama sitesi?** DuckDuckGo, tek sabit.
- **Yeri?** Güncelleyici, tepsi ve kısayollardan sonra.

Ölçüme kalan, tasarımı değiştirmeyen: görünüm başına bellek, `dragRegion`'ın görünüm
altında kalan kısmı.
