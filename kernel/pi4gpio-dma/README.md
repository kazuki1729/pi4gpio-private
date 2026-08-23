# BCM2711 DMA helper compile-only skeleton

このdirectoryは、Pi4gpioのDMA samplingを将来kernel側で実装するためのPrivate設計基盤である。現在のmodule sourceはcompile確認専用であり、`module_init`が常に`-EOPNOTSUPP`を返すためloadできない。

## 現在含まれるもの

- Rust contractと同じ固定幅layoutを持つversion 1 C UAPI header
- ioctl magic `'4'`、32 command枠、5本のversion 1 `_IOWR` envelope
- Cの`_Static_assert`によるsize・offset・command encode試験（native / 32-bit）
- `ARCH_BCM2835 || COMPILE_TEST`向けKconfig skeleton
- platform driverの形だけをcompileする非稼働module source
- runtime APIとioctl callbackが存在しないことを確認するPython試験
- Device Tree resource予約の設計条件

## 意図的に含まれないもの

- ioctl callbackとfile operations
- device node、mmap、coherent DMA allocation
- MMIO mapping、DMA channel取得、control block生成
- PCM・GPIO register操作
- Device Tree overlay、channel番号、IRQ、address
- module load、Piへの配備、service変更

## Private compile確認

Ubuntuのuserspace headerでUAPI layoutを確認する場合:

```bash
make -C kernel/pi4gpio-dma uapi-test
python3 -m unittest discover -s kernel/pi4gpio-dma/tests -p 'test_*.py' -v
```

Linux kernel headersに対するexternal module compileはPrivate GitHub Actionsだけで実行する。生成された`.ko`はartifactとして保存・配布しない。

実機向けruntime実装へ進む前に、対象Piのkernel version、Device Tree、DMA channel mask、channel IRQ、PCM/I2S使用状況を読み取り専用で確認する必要がある。
