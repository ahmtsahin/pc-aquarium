# PC Aquarium

[English](README.md)

**Bilgisayarının akvaryumu.** Çalışan her program bir balıktır: bellek kullanımı balığın boyunu,
işlemci kullanımı yüzme hızını belirler. Ağ bağlantıları, gittikleri ülkenin bayrağını taşıyan
baloncuklar olarak yüzeye çıkar. Windows ve Linux'ta ekran kartı da bir denizanasıdır. Rust ile
yazılmıştır; pencere, tam ekran, ekran koruyucu ya da masaüstü simgelerinin arkasında **canlı duvar
kâğıdı** olarak çalışır (Windows, macOS ve Linux).

![Gündüz](media/day.jpg)

## Kim hangi balık?

| Program | Balık |
|---|---|
| Tarayıcılar (Chrome, Edge, Firefox…) ve 2 GB'tan çok bellek kullanan her program | Kambur balina |
| Windows Defender ve öteki güvenlik yazılımları | Köpekbalığı |
| `svchost` kopyaları ve küçük yardımcı süreçler | Sardalya sürüsü |
| Geliştirme araçları (VS Code, Python, Node, terminal…) | Palamut |
| Sohbet ve posta (Discord, Teams, WhatsApp, ChatGPT…) | Palyaço balığı (anemonun çevresinde) |
| Müzik, video, oyun | Cerrah balıkları, Mağribi idolü |
| Ofis ve dosya araçları | Çipura |
| Windows'un çekirdek süreçleri (Gezgin, kayıt defteri…) | Orfoz |
| Ekran kartı ve çizim programları | Vatoz |
| KDE Plasma masaüstü | Deniz kaplumbağası |

Aynı programın bütün süreçleri tek balıkta toplanır (Chrome'un onlarca süreci tek balinadır;
macOS'ta `.app` paketlerinin yardımcı süreçleri ana uygulamanın altında birleşir).
Balığın belleği bu süreçlerin özel çalışma kümelerinin (macOS'ta fiziksel ayak izinin) toplamıdır;
yani Görev Yöneticisi'nin ya da Etkinlik Monitörü'nün "Bellek" sütununda gösterdiği sayıdır. Çalışırken belleği 2 GB'ı aşan program olduğu yerde balinaya dönüşür;
1,6 GB'ın altına inince eski türüne döner.
Linux'ta program, süreçlerinin çalıştırdığı dosyadır: tarayıcı ve bütün yardımcıları orada da tek
balıktır. Belleği, GNOME Sistem İzleyicisi'nin gösterdiği sayıdır (bellekte duran eksi paylaşılan).
Arka plan hizmetleri (systemd birimleri) Windows'taki `svchost` kopyalarının yerini tutar ve sardalya
sürüsüne katılır; masaüstü kabuğu, oturum ve dosya yöneticisi orfozdur.
Yeni açılan program kenardan yüzerek girer, kapanan hızla yüzüp gider. Küçük balıklar köpekbalığından kaçar.

## Kullanım

[Son sürümden](../../releases/latest) indir; kurulum yok.

- **Windows:** zip dosyasını aç ve `pc-aquarium.exe` dosyasına çift tıkla. (Zip'i açmadan da çalışır,
  ama o zaman "Windows açılınca başlat" seçeneği geçici bir klasörü hatırlar.)
- **Linux:** `tar.gz` dosyasını aç ve açılan klasörde `./pc-aquarium` komutunu çalıştır. x86-64 ve
  glibc 2.35 ya da daha yenisi (Ubuntu 22.04 ve sonrası) ile ekran kartının Vulkan sürücüsü gerekir.
  Masaüstlerine göre davranışı [Linux](#linux) bölümünde, uygulama menüsüne ekleme
  [Derleme](#derleme) bölümünde yazılıdır.
- **macOS:** macOS zip dosyasını aç ve **PC Aquarium** uygulamasını çalıştır (Apple Silicon ve Intel
  Mac'ler için tek uygulama). Uygulama Apple'ın onayından geçmediği için macOS ilk açılışta engeller:
  **Sistem Ayarları**'nda **Gizlilik ve Güvenlik** bölümüne girip **Yine de Aç**'ı seç.

Balığın üstüne gelince programın bellek, işlemci ve bağlantı bilgisi, Windows'ta ekran kartı yükü de
görünür. **Sol tık** yem atar, **sağ tık** yakındaki balıkları ürkütür.

| Tuş | İşlev |
|---|---|
| `W` | Duvar kâğıdı modu (masaüstü simgelerinin arkası) |
| `F11` / `F` | Tam ekran |
| `L` | Ad etiketleri: büyük balıklar / hepsi / kapalı |
| `H` | Sistem özeti paneli |
| `M` | Ekran: ana ekran / 2. ekran / … / bütün ekranlar (birden çok ekran varsa) |
| `T` | Günün saati: bilgisayarın saati / sabah / öğle / gün batımı / gece |
| `D` | Demo verisi (kendi program listeni göstermeden ekran görüntüsü almak için) |
| `S` / `F12` | Görüntüyü `Resimler\PC Aquarium` klasörüne kaydeder: panel, bilgi kartı ve bildirimler görüntüye girmez, ad etiketleri `L` ile seçildiği gibi kalır |
| `G` | Sıradaki dil |
| `Esc` | Çıkış |

Sağ üstteki panel işlemciyi, belleği, Windows ve Linux'ta ekran kartının yükünü ve belleğini, bir de
ağ hızını gösterir: ↓ indirme, ↑ yükleme. Aynı trafiği iki kez saymamak için Windows ve Linux'ta
yalnızca fiziksel bağdaştırıcılar hesaba katılır. macOS'ta Wi-Fi ve Ethernet için `en0` gibi
numaralı `en` arayüzleri sayılır. Paneli fareyle tutup istediğin yere taşıyabilirsin; yeri hatırlanır.
Duvar kâğıdı modunda paneli sürüklerken masaüstü kendi seçim dikdörtgenini de çizer.

Ekran kartını bir **denizanası** temsil eder: Windows'ta performans sayaçları varsa, Linux'ta NVIDIA
ve AMD kartlarında (bkz. [Linux](#linux)). Yük arttıkça daha sık kasılır, ekran kartı belleği
doldukça pembe ışık yükselir. Tümleşik kartlarda ayrılmış ve paylaşılan bellek birlikte, harici
kartlarda yalnızca ayrılmış video belleği gösterilir. Üstüne gelince en etkin beş program listelenir
ve balıkları vurgulanır. Kart ve her program için en yoğun motor gösterildiğinden yüzdeler
toplanmaz. Birden çok kart varsa ayrılmış belleği en büyük olan izlenir. Örnek veride (`--demo`) her
platformda görülebilir.

![Denizanasının üstüne gelince ekran kartının yükü, belleği ve onu kullanan programlar görünür](media/jellyfish.webp)

Paneldeki bayraklar, programlarının o an açık bağlantılarının gittiği ülkeleri gösterir
(sayı, bağlantı sayısıdır). **Bir bayrağın üstüne gelince** o ülkeye bağlanan programlar listelenir ve
akvaryumda yalnızca o programların balıkları etiketlenir; `+N` yazısının üstünde sığmayan ülkeler görünür.

Duvar kâğıdı modunda pencere klavye almaz; ayarlar ve çıkış **bildirim alanındaki / menü çubuğundaki / sistem tepsisindeki balık simgesinin**
menüsündedir. Açılışta duvar kâğıdı olarak başlatma seçeneği de oradadır (programın o anki
konumunu kaydeder; dosyayı taşırsan seçeneği kapatıp yeniden aç). Masaüstüne tıklamak yem atar; sağ tık
masaüstünün kendi menüsünü açtığı için bu modda balıkları **orta tık** (macOS'ta **Option+tık** da) ürkütür.
Windows'ta Gezgin yeniden başlarsa duvar kâğıdı birkaç saniye içinde kendiliğinden geri gelir.

### Linux

Linux desteği yenidir. Ubuntu 26.04 üzerinde, elde bir Linux masaüstü olmadan yazıldı ve sınandı:
ekransız X11 oturumlarında (Openbox, i3 ve pencere yöneticisiz; tepsi olarak Xfce paneli), ekransız
bir Weston oturumunda ve GNOME'un pencere yöneticisi Mutter altında; KDE Plasma bölümü de Debian 12
üzerinde ekransız bir Plasma 5.27 oturumunda. O bölümü bir kullanıcı da NVIDIA kartlı gerçek bir
Plasma 5.27 masaüstünde denedi ([#6](../../issues/6)). Aşağıda öteki masaüstleri için yazılanlar
beklenen davranıştır; gerçek masaüstlerinden gelecek bildirimler değerlidir.

- **Pencere ve tam ekran:** Wayland'de de X11'de de doğrudan çalışır.
- **Duvar kâğıdı:** pencere yöneticilerinin bütün pencerelerin altında tuttuğu "masaüstü" türünde
  bir penceredir. Bir X11 penceresidir; Wayland oturumunda XWayland üstünden açılır ve duvar kâğıdı
  ile pencere arasında geçerken uygulama kendini yeniden başlatır.
- **Masaüstü simgeleri:** GNOME (Ubuntu'daki gibi bir simge eklentisiyle), Cinnamon ve Budgie'de
  simgeler ayrı bir katmandır ve akvaryumun üstünde görünür kalır. KDE Plasma 5'te de görünür
  kalırlar, ama başka bir yoldan: sıradaki maddeye bak. Xfce, MATE ve LXQt simgeleri ve duvar
  kâğıdını tek pencerede çizer: orada akvaryum o pencerenin üstüne gelir ve simgeleri örter (bu
  masaüstlerinde henüz denenmedi).
- **KDE Plasma:** Plasma da simgeleri ve duvar kâğıdını tek pencerede çizer, ama duvar kâğıdının
  küçük bir program olmasına izin verir. Plasma 5'in X11 oturumunda uygulama bundan yararlanır: ev
  klasörüne "PC Aquarium" adında bir duvar kâğıdı türü koyar
  (`~/.local/share/plasma/wallpapers/com.pcaquarium.wallpaper`) ve gösterildiği ekranları bu türe
  çevirir. Bu tür hiçbir şey çizmez; Plasma'nın masaüstünün altında kendi penceresinde duran
  akvaryum böylece simgelerin arkasında görünür. Duvar kâğıdı modundan ya da uygulamadan çıkınca
  kendi duvar kâğıdı ayarın geri gelir, uygulama zorla kapatılırsa da birkaç saniye içinde; oturum
  ondan önce kapanırsa bu tür, bir sonraki açılışta akvaryumsuz geçen 20 saniyenin sonunda onu
  kendisi geri koyar. Bunun için pencere yöneticisinin birleştirmesi (compositing) açık olmalıdır;
  ilk ayarda öyledir. O kapalıyken, Plasma 6'da ve Wayland oturumlarında akvaryum simgeleri örter.
  `--wallpaper-strategy above` her yerde bunu ister ve Plasma'nın ayarlarına dokunmaz.
- **Döşemeli pencere yöneticileri:** masaüstü katmanı olmayanlarda (i3, dwm) akvaryum, yönetimin
  dışında, en alta konur. X11 pencereleri için böyle bir katmanı olmayan Wayland bileştiricilerinde
  (Sway, Hyprland) duvar kâğıdı olarak gösterilemez; orada pencere ya da tam ekran çalışır.
- **Tepsi simgesi:** KDE Plasma, Xfce, Cinnamon, MATE, LXQt, Budgie, Waybar ve AppIndicator
  eklentili GNOME (Ubuntu'da hazır gelir) gösterir. Tepsi yoksa duvar kâğıdı klavyeyi alır:
  masaüstüne tıkla, sonra pencere için `W`, çıkış için `Q`.
- **Fare:** imlecin akvaryuma ulaştığı her yerde tıklama ve üstüne gelme çalışır. Wayland'de GNOME'un
  masaüstü simgeleri katmanının altındayken çalışmaz: imleci o katman alır.
- **Programlar ve bağlantılar:** `/proc`'tan okunur. Bağlantılar kendi programların için gösterilir;
  başka kullanıcıların hizmetlerininkini bir programa bağlamak (`ss -p`'de olduğu gibi) yönetici ister.
- **GPU denizanası:** NVIDIA kartları, sürücüyle birlikte gelen NVML kitaplığından okunur
  (`nvidia-smi` de onu kullanır), AMD kartları `amdgpu` sürücüsünün dosyalarından. NVIDIA'da bir
  programın payı son altı saniyenin ortalamasıdır, çünkü sürücü yalnızca o an yakaladığı programları
  yazar. AMD'de yalnızca kendi programlarının payı okunabilir. Kendini kapatmış kart, okumak için
  uyandırılmaz. Intel kartları henüz okunmaz. Bir kullanıcı GeForce GTX 1070 Ti'de (Debian 12,
  KDE Plasma 5.27) çalıştığını doğruladı. Gerçek bir AMD kartında henüz denenmedi; gelecek
  bildirimler değerlidir.
- **Kare zamanlaması:** 30 karelik duvar kâğıdı zamanlayıcıyla tutulur, ekranın yenilemesine
  kilitlenmez. Ekran pencerelerle kaplıyken 2 kareye düşme, yalnızca X11 pencerelerini görür.
- **Ekran kartı:** Vulkan. Vulkan sürücüsü olmayan yerde (sanal makine, WSL) yazılımla çizer:
  saniyede yaklaşık iki kare. WSL ekran kartına Mesa'nın Direct3D 12 sürücüsüyle (`dzn`) ulaşır;
  Ubuntu'nun Mesa'sında bu sürücü yoktur. Sürücü kaynaktan derlendiğinde program
  `WGPU_ALLOW_UNDERLYING_NONCOMPLIANT_ADAPTER=1` ile başlatılır: Vulkan uyumluluk sınavından
  geçmemiş sürücüler yoksa gizli kalır.

### Birden çok ekran

Birden çok ekran bağlıysa simge menüsündeki **Ekran** alt menüsünden akvaryumun nerede duracağı seçilir:
ana ekran, öteki ekranlardan biri ya da **bütün ekranlar**. "Bütün ekranlar" tek, geniş bir akvaryumdur:
balıklar bir ekrandan ötekine yüzer. Panel, bildirimler ve yardım satırı ana ekranda kalır (iki ekranın
birleşim yerine düşmesinler diye). Seçim hatırlanır; ekran takılıp çıkarılınca ya da çözünürlük değişince
duvar kâğıdı yeniden yerleşir. Ekranlar şöyle numaralanır: 1 ana ekran, ötekiler soldan sağa.

![İki ekrana yayılmış akvaryum](media/two-screens.jpg)

Sistem de sahneye yansır: işlemci yükü arttıkça akıntı güçlenir, bellek dolmaya yaklaştıkça su bulanır,
işlemciyi yoran programın balığı solungaçlarından kabarcık çıkarır. Işık, bilgisayarın saatine göre
gündüzden geceye döner.

Arka plan, simge menüsündeki **Manzara** alt menüsünden seçilir: mercan resifi, kelp ormanı, gemi
batığı, batık tapınak ya da derin deniz. Seçim hatırlanır. Derin deniz günün her saatinde karanlıktır.

![Kelp ormanı, gemi batığı, batık tapınak ve derin deniz](media/backgrounds.jpg)

### Komut satırı

| Seçenek | Ne yapar |
|---|---|
| `--wallpaper` | Duvar kâğıdı olarak açar |
| `--fullscreen` | Tam ekran açar |
| `--monitor N` | Kullanılacak ekran (1 ana ekran, 2, …); verilmezse menüde seçilen |
| `--span` | Bütün ekranlara yayar: tek geniş akvaryum |
| `--demo` | Örnek veriyle çalışır |
| `--labels big\|all\|off`, `--no-panel` | Etiketler ve panel |
| `--hour 0-24` | Günün saatini sabitler |
| `--scene ad` | Manzara: `reef` (mercan resifi), `kelp` (kelp ormanı), `wreck` (gemi batığı), `temple` (batık tapınak), `deep` (derin deniz); verilmezse menüde seçilen |
| `--fps N` | Kare hızını en çok N ile sınırlar. Verilmezse duvar kâğıdı en çok 30 kare/sn çizer. Pencere, tam ekran ve ekran koruyucu ekranın yenilemesine uyarak yaklaşık 60 kare/sn çizer: 60, 120 ve 240 Hz'de 60, 144 Hz'de 72, 75 Hz'de 75. |
| `--eco` | Pencere ve tam ekranda 3 saniye boyunca giriş olmazsa kare hızını 30'a indirir. Fare, klavye veya dokunmatik ekran kullanıldığında kare hızı eski değerine döner. `--fps N` verilirse o değer geçerlidir. |
| `--scale 0.3-1` | Sahnenin çizim ölçeğini sabitler ve otomatik ayarlamayı kapatır. Tam çözünürlük için `--scale 1` kullanılır. |
| `--lang kod` | Arayüz dili: `en`, `tr`, `de`, `fr`, `es`, `it`, `pt`, `ru`; verilmezse sistemin görüntüleme dili |
| `--shot dosya.png` | Pencere açmadan tek kare kaydeder (`--size 1920x1080`, `--warm saniye`) |
| `/s` | Ekran koruyucu: dosyayı `pc-aquarium.scr` adıyla kopyalayıp sağ tık → Yükle |

## Dil

Arayüz sekiz dildedir: İngilizce, Türkçe, Almanca, Fransızca, İspanyolca, İtalyanca, Portekizce ve
Rusça. Sistemin görüntüleme dili bunlardan biriyse o dilde, değilse İngilizce açılır. Panel,
bilgi kartları, bildirimler, simge menüsü, ülke adları ve Windows'un kendi programlarının adları
seçili dilde yazılır; sayılar da dile uyar (`2,70 GB` / `2.70 GB`).

![Sekiz dilde panel](media/languages.jpg)

Dil çalışırken de değiştirilebilir: `G` tuşu sıradaki dile geçer; simge
menüsündeki **Dil** alt menüsünde bütün diller ve sistemin dili seçeneği vardır. Seçim hatırlanır
(Windows'ta `%APPDATA%\PC Aquarium\settings.txt`, macOS'ta `~/Library/Application Support/PC Aquarium/settings.txt`, Linux'ta `~/.config/pc-aquarium/settings.txt`). Yalnızca tek çalıştırma için `--lang de` gibi bir seçenek
kullanılabilir (`en`, `tr`, `de`, `fr`, `es`, `it`, `pt`, `ru`).

Hata iletileri ve komut satırı çıktıları Türkçede Türkçe, öteki dillerde İngilizcedir.

## Gizlilik

Hiçbir veri bilgisayardan dışarı gönderilmez. Program yalnızca çalışan süreçlerin adını, bellek,
işlemci ve ekran kartı kullanımını, açık TCP bağlantılarını ve ağ bağdaştırıcılarının kaç bayt
taşıdığını okur. Bağlantıların ülkesi, uygulamaya gömülü tabloda aranır: IP Geolocation by
[DB-IP](https://db-ip.com) (CC BY 4.0). İçerik dağıtım ağlarında (Cloudflare, Google) tablo, sunucunun
gerçek yerini değil adresin kayıtlı olduğu ülkeyi gösterir.

## Derleme

Rust gerekir (Windows'ta MSVC araç zinciri, macOS'ta Xcode Command Line Tools, Linux'ta bir C
derleyicisi ve bağlayıcısı: Debian ve Ubuntu'da `sudo apt install build-essential`, Fedora'da
`sudo dnf install gcc`):

```
cargo build --release
cargo test
```

Olağan derlemede exe'nin içinde ev ve proje klasörlerinin yolları kalır (kütüphanelerin hata
iletilerinin parçasıdır). Yayımlanacak dosyayı bunlar olmadan derlemek için:

```
powershell -File tools\release.ps1
```

macOS'ta imzalı `PC Aquarium.app` paketini yerel yollar olmadan oluşturmak için:

```
./tools/bundle_macos.sh
```

Çıktı `target/release/PC Aquarium.app` ve yanında, yayımlanacak zip dosyasıdır. Komutun başına
`UNIVERSAL=1` yazılırsa Apple Silicon ve Intel Mac'ler için tek bir uygulama derlenir; CI iş akışında
bunu yapan (elle başlatılan) bir iş vardır.

Linux'ta derleme için geliştirme paketi gerekmez: X11, Wayland ve Vulkan kitaplıkları program
çalışırken yüklenir. Çalıştırmak için ekran kartının Vulkan sürücüsü (Debian ve Ubuntu'da
`mesa-vulkan-drivers` ya da NVIDIA sürücüsü) ve X11'de `libxkbcommon-x11` kurulu olmalıdır. Programı
yerel yollar olmadan derleyip başlatıcı dosyası ve simgesiyle paketlemek için:

```
./tools/package_linux.sh
```

Çıktı `target/release/pc-aquarium-<sürüm>-linux-x86_64.tar.gz` dosyasıdır. Linux'ta derlenen dosya,
C kitaplığı derlendiği makineninki kadar yeni olan dağıtımlarda çalışır; bu yüzden CI iş akışında
paketi Ubuntu 22.04'te derleyen (elle başlatılan) bir iş vardır. Açılan programı uygulama menüsüne
eklemek için:

```
install -Dm755 pc-aquarium ~/.local/bin/pc-aquarium
install -Dm644 pc-aquarium.desktop ~/.local/share/applications/pc-aquarium.desktop
install -Dm644 pc-aquarium.png ~/.local/share/icons/hicolor/256x256/apps/pc-aquarium.png
```

Ülke tablosunu yenilemek için DB-IP'nin "IP to Country Lite" CSV dosyasını indirip:

```
cargo run --release --bin geoprep -- dbip-country-lite-YYYY-AA.csv assets/ipcountry.bin
```

## Ölçümler ve sınırlar

Varsayılan ölçek çıktı boyutuna bağlıdır. Ekran kartı birkaç saniye boyunca hedef hıza
yetişemezse sahnenin çözünürlüğü adım adım düşer. Hedef hıza yakın 10 saniye geçince bir
üst basamak denenir. Hız yeniden düşerse bekleme süresi her denemede iki katına çıkar ve
iki dakikayı geçmez. Arayüz hep tam çözünürlükte çizilir.

AMD Radeon 780M (tümleşik ekran kartı), 1920×1080: pencere ve tam ekranda saniyede 60 kare, duvar
kâğıdında 30 kare sınırı; tek işlemci çekirdeğinin %6-9'u ve yaklaşık 460 MB bellek, çoğu ekran
kartı belleği. Masaüstü başka bir pencereyle kaplıyken çizim saniyede 2 kareye düşer (akvaryum
iki ekrana yayılmışsa ikisi de kaplıyken).
İki ekrana yayılmış (3840×1084) duvar kâğıdı da saniyede 30 kareyi tutar; sahne 0,82 ölçekle çizilir.

Apple M2 (Metal, 1920×1080) üzerinde duvar kâğıdı görünürken (`CVDisplayLink`, 144 Hz / 5) saniyede ~29 kare hızında tek çekirdeğin yaklaşık %17'si (toplam işlemcinin ~%2,2'si) ve ~155 MB RSS / ~355 MB fiziksel ayak izi harcanır; masaüstü pencerelerle kaplıyken saniyede 2 karede tek çekirdeğin yaklaşık %2,4'ü (toplam işlemcinin ~%0,3'ü) kullanılır.

- Bu belleğin çoğu balık dokuları ve çizilen kareler; tümleşik ekran kartında bunlar normal RAM'den
  ayrılır. Görev Yöneticisi'nin Bellek sütunu bunu açılışta gösterir, Windows programın çalışma
  kümesini kırpınca 15 MB civarına iner; Ayrıntılar sekmesindeki paylaşılan GPU belleği sütunu ise
  saymaya devam eder.
- Kare sınırı ekranın yenilemesine kilitlenir: 60 Hz ekranda 30 kare, her kare tam iki yenileme
  boyunca gösterilir (yalnızca zamanlayıcıyla sınırlansaydı bazı kareler bir, bazıları üç yenileme
  görünür, yavaş yüzen büyük balıklar takılıyormuş gibi olurdu). Yenileme hızı sınıra tam bölünmüyorsa
  sınır aşılmadan en yakın tam bölüme inilir (144 Hz ekranda 28,8 kare). Pencere, tam ekran ve ekran
  koruyucuda 60 bir sınır değil hedeftir: 144 Hz ekranda 48 değil 72 kare çizilir.
- Ekranların yenileme hızı farklıysa duvar kâğıdı ana ekrana, pencere ve tam ekran ise bulunduğu
  ekrana ayak uydurur.
- Linux'ta ekransız oturumlarda ve bir kullanıcının KDE Plasma masaüstünde denendi (bkz.
  [Linux](#linux)). Ekran kartıyla yalnızca WSL'de, Radeon 780M üzerinde Mesa'nın Direct3D 12
  sürücüsüyle ölçüldü (1920×1080): yüz balıkla duvar kâğıdında saniyede 30, pencerede ve tam ekranda
  60 kare. Bir Linux masaüstünden ölçüm henüz yok.
- Windows 10/11 ve macOS (Apple Silicon / Metal) desteklenir. Duvar kâğıdı modu Windows 11 (derleme 26300) ve macOS üzerinde denendi;
  Windows 10'un eski masaüstü katmanı düzeni de kodda desteklenir ama denenmedi.
- Balıklar ve sahne kodla üretilir (hazır model ya da doku yok); yakın çekimde fotoğraf gerçekliğinde değildir.

## Lisans

PC Aquarium [MIT lisansı](LICENSE) ile yayımlanır: lisans metni yanında kaldığı sürece serbestçe
kullanabilir, değiştirebilir ve paylaşabilirsin. Ülke tablosu kendi lisansını (CC BY 4.0) korur;
kullanılan Rust kütüphaneleri de öyle, listesi [THIRD-PARTY.md](THIRD-PARTY.md) dosyasındadır.
