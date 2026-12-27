# WinOS 0.6.0 — test report (२७ डिसेम्बर २०२६)

**कुनै पनि physical phone वा असली GPU मा test भएको छैन। Mali-G52 मा hardware acceleration चल्छ भन्ने प्रमाणित छैन।**

| | |
|---|---|
| APK | WinOS-0.6.0-arm64.apk (versionCode 9, 148,167,621 bytes) |
| SHA-256 | `68ca045f7a94ff223e2d889f966469718f72f806cda51b90dc35e5a3a026c7ca` |
| Signature | अघिल्ला version कै key (cert `805b2f26…7d22a0`) |
| Code | GitHub `main`, commit `10a7c9a` |

## १. CI (GitHub Actions, run 52064077003) — सबै pass

यो run `main` को code (runtime र app) मा हो; त्यसपछिको commit मा documents, checksum र `.gitignore` मात्र बदलिएको छ।

- **ARM64 Linux server (GPU छैन):** पुराना सबै Windows program test; bridge बाट Direct3D 9 (32/64-bit), Direct3D 11 (64-bit), Zink OpenGL (32/64-bit), software Vulkan मा; चित्रको रङ समेत जाँचियो।
- **.NET:** .NET 5, 6, 7, 8 को एक-एक सानो self-contained x64 program खुल्यो।
- **Android 15 container (Vulkan GPU छैन):** सबै जाँच pass। त्यहाँ bridge ले केही draw गरेको छैन।
- CI को APK अस्थायी signature को थियो; तपाईंलाई दिएको APK यही code बाट छुट्टै बनाई sign गरिएको हो।

## २. यो computer (x86_64, QEMU, software Vulkan)

- `scripts/release.sh`: format, clippy, unit/protocol tests, APK verification pass।
- 0.5.0 को runtime माथि 0.6.0 को assets: drive C: को file रह्यो, नयाँ OpenGL library र bridge आफैँ बस्यो, Zink चल्यो। (Android मा APK install गरेर update जाँचिएको होइन।)
- Emulator ढिलो भएकाले दुई पुराना processor test पहिलो पटक समयभित्र सकिएनन्; लामो समय दिँदा pass भए।

## ३. Real device

कुनै पनि छैन।

## थाहा भएका सीमा

1. Mali, PowerVR, Xclipse मा bridge experimental र अप्रमाणित: कालो/गलत चित्र वा crash हुन सक्छ। त्यस्तो भए Runtime > Direct3D > **Processor (OpenGL)** रोज्नुहोस्।
2. Android मा bridge ले अहिलेसम्म एउटा पनि Vulkan frame बनाएको छैन।
3. Bridge मा DXVK 1.10.3 मात्र (Direct3D 9–11)। DirectX 12 र Vulkan program चल्दैनन्।
4. Zink आफैँ रोज्नुपर्छ; धेरै Mali driver मा चाहिने सुविधा (null descriptor) नभएकाले विकल्प देखिँदैन।
5. Frame CPU बाट copy हुन्छ, त्यसैले ठूलो resolution मा ढिलो हुन सक्छ।
6. VirGL (OpenGL over GLES) थपिएको छैन।
7. Visual C++ Redistributable समावेश छैन र त्यसबाट बनेको कुनै program test भएको छैन। .NET को ठूला/वास्तविक application, WinForms/WPF (.NET 5+) test भएको छैन।

## Mali-G52 phone मा के जाँच्ने

1. पुरानो app uninstall नगरी माथिबाट install गर्नुहोस्।
2. Runtime page को **Vulkan** लेखिएको लाइन हेर्नुहोस्।
3. एउटा Direct3D 9 वा 11 program वा game चलाउनुहोस्।
4. Diagnostics report र screenshot पठाउनुहोस्। त्यसपछि मात्र "Mali मा चल्छ/चल्दैन" भन्न सकिन्छ।
