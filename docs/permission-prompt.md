# Hazır izin penceresi

Tasarım ve kod, 2026-12-25 (`packages/api/src/prompt.ts`). Gerçek pencerede CI'nın `wpe` ve
`windows` işleri deniyor (`tools/ci/permission-page.ts`).

## Ne ve neden

`webPermissions`'ta `"ask"` yazan uygulama soruyu bugün kendi çiziyor
(`onPermissionRequest`). Küçük bir uygulama için bu fazla iş: metin, klavye, sıraya koyma,
süre dolunca kapatma. Hazır bir pencere bunu tek satıra indirir:

```ts
import { onPermissionRequest, permissionPrompt } from "@lepton-desk/api/permission";

await onPermissionRequest(permissionPrompt());
```

Kendi penceresini çizmek isteyen için hiçbir şey değişmez.

## Nerede çizilir: sayfada

| Yol | Artısı | Eksisi |
|---|---|---|
| **Sayfada, SDK'nın `<dialog>`'u (öneri)** | WPE ve WebView2'de aynı; çekirdeğe kod girmez; uygulamanın temasına uyar | sayfanın içinde: sayfa donmuşsa soru da donar |
| Sistemin penceresi | Windows'ta tanıdık (`TaskDialogIndirect`) | Linux'ta araç takımı olmadan karşılığı yok; iki ayrı davranış |
| Çekirdeğin kendi penceresi | sayfadan bağımsız | metin, odak ve erişilebilirlik baştan yazılır |

Sayfada çizmek güvenliği düşürmez. Soruyu cevaplayan zaten uygulamanın sayfası: isterse hiç
sormadan `respond(id, true)` diyebilir. Korunan taraf çerçevedeki yabancı site, o da ana
sayfanın DOM'una erişemez (farklı köken).

## Davranış

- `showModal()` ile açılan `<dialog>`, kapalı bir shadow root içinde: uygulamanın CSS'i onu,
  o da uygulamayı bozmaz. Stil `adoptedStyleSheets` ile verilir, satır içi stil yok (CI
  `style-src 'none'` altında deniyor).
- Düğmeler: **İzin verme** ve **İzin ver**. Odak "İzin verme"de açılır; Esc de reddeder.
  Yanlışlıkla Enter'a basan izin vermiş olmaz.
- Aynı anda tek soru: sonrakiler sırada bekler. Bekleyenin de süresi işler (çekirdekte bir
  dakika), dolarsa hiç gösterilmeden düşer.
- `signal` iptal olunca pencere kapanır.
- `origin` varsa ve `location.origin` değilse metinde site yazar. WPE'de köken bilinmediği
  için yalnız uygulamanın adı yazar; çerçevede yabancı site açan uygulama WPE'de bunu bilmeli.
- Dil: `navigator.language` Türkçe ise Türkçe, değilse İngilizce (`setup.exe` ile aynı).
  Dokuz türün hepsinin metni vardır.
- Açık ve koyu tema: `prefers-color-scheme`.

## Seçenekler

```ts
permissionPrompt({
  remember: true, // aynı tür ve köken için cevabı sayfa yeniden yüklenene kadar tutar
  text: ({ kinds, origin }) => ({ title, body, allow, deny, lang: "tr" }), // kendi metni
});
```

`remember` varsayılan olarak kapalı. Cevabı kalıcı saklamak yok: geri almanın yeri (ayarlar
ekranı) uygulamanın işi, olmadan kalıcı izin vermek yanlış olur.

## Yapmadıkları

- `permissions` (komut izinleri) için soru sormaz: onlar derlemede bellidir.
- Servo'da çıkmaz: bu özellikler orada kapalı, istek gelmiyor.

## Sınama

- Pencere açmadan: sıra, iptal, `remember` ve metin tablosu SDK testlerinde.
- CI'da `wpe` ve `windows` işlerinde: soru görünür, Tab ve Enter ile `granted`, süre
  dolunca kapanır, ekran görüntüsü saklanır.
- Görünmez Edge'de denendi (2026-12-25): Esc reddediyor ve odağı geri veriyor; yalnız Enter reddediyor, Tab ve Enter izin
  veriyor; koyu tema; erişilebilirlik ağacında ad, açıklama ve `modal`. Bulunan ve düzeltilen: uygulamanın
  `div { display: none }` gibi bir stili pencereyi gizliyordu, harf aralığı ve yön gibi devralınan stiller içeri
  sızıyordu, metnin dili (`lang`) yazılmıyordu, tuşlar uygulamanın kısayollarına da gidiyordu.
- Denenmedi: gerçek bir ekran okuyucu, çerçevedeki başka bir sitenin isteği, kamera ile mikrofonun birlikte istenmesi.
