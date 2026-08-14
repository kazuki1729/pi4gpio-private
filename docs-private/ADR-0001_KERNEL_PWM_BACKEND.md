# ADR-0001: Hardware PWMの初期backendにLinux PWM subsystemを使用する

**Status:** Accepted

**Date:** 2026-08-15

**Deciders:** kazuki1729

## Context

Pi4gpioはRaspberry Pi 4でpigpioの機能的上位互換を目指している。hardware PWMでは、GPIO12・13・18・19、共有channel、period、duty cycle、polarity、停止時safe stateを一つのresource ownership境界で扱う必要がある。

一方、稼働中の30日検証環境へ開発版を配備せず、boot overlay、GPIO alternate function、service、再起動を変更しないことが現在の制約である。

Linux kernelのPWM subsystemはPWMを排他的resourceとして扱い、userspace sysfsでperiod、duty cycle、polarity、enableを提供する。ただし、要求値が実際にどの値でhardwareへ適用されたかをconsumerが取得する方法はない。この制約により、sysfs backendだけでpigpioと同等のclock divisor・range・周波数誤差を保証することはできない。

参照:

- https://kernel.org/doc/html/next/driver-api/pwm.html
- https://www.raspberrypi.com/documentation/computers/raspberry-pi.html#gpio
- https://datasheets.raspberrypi.com/bcm2711/bcm2711-peripherals.pdf

## Decision

初期実装は、frontendとhardware実装を分離する`PwmBackend` contract、実機非接続試験用`FakePwmBackend`、Linux kernel PWM sysfsを操作する`LinuxSysfsPwmBackend`の3層とする。

sysfs backendはchannelの暗黙export、boot overlay変更、GPIO alternate function変更を行わない。明示的な配備手順で事前にexportされたchannelだけを受け入れる。設定変更時は、disable、duty 0、polarity、period、duty、enableの順に適用し、period縮小時の途中状態が`duty > period`にならないようにする。

BCM2711 registerへ直接アクセスするbackendは、clock・channel競合、権限分離、safe shutdown、実測方法を確定した後の別実装とする。sysfs backendの存在だけを根拠にpigpio互換または周波数精度を主張しない。

## Options Considered

### Option A: Linux PWM subsystem

| Dimension | Assessment |
|---|---|
| Complexity | Low |
| Isolation | Kernel ownershipを利用可能 |
| Timing control | period/duty指定は可能だが実適用値を取得できない |
| Deployment | overlay・export・権限設定を別途要する |

### Option B: BCM2711 registerへの直接MMIO

| Dimension | Assessment |
|---|---|
| Complexity | High |
| Isolation | 独自のclock・channel arbitrationが必要 |
| Timing control | divisor・rangeを直接制御可能 |
| Deployment | 強い権限と厳密な競合・復旧設計が必要 |

### Option C: pigpioを内部backendとして利用

| Dimension | Assessment |
|---|---|
| Complexity | Medium |
| Isolation | ownershipが二重化する |
| Compatibility | pigpio依存のままで上位互換正本にならない |
| Deployment | pigpiodとの競合管理が必要 |

## Trade-off Analysis

初期段階ではOption Aが最も安全にbackend contractとownership統合を検証できる。Option Bは最終的な精密互換に必要となる可能性が高いが、実機測定前に選ぶとclock・audio・SPIなどとの競合や停止時状態を誤る危険がある。Option Cは移行adapterとしては利用できても、Pi4gpioの単一resource arbiterという設計に反する。

## Consequences

- fake filesystemでapply・disable・validationをCI検証できる。
- 実機設定を変更せずhardware PWM層の開発を進められる。
- sysfs channelは配備側で事前exportする必要がある。
- 実測前は対応周波数範囲、誤差、pigpio互換を宣言できない。
- 将来のdirect BCM2711 backendも同じ`PwmBackend` contractへ実装できる。

## Action Items

1. [x] backend contract、fake backend、sysfs backendを実装する。
2. [x] Pi 4のGPIOと2 channelの対応を事前検証する。
3. [x] daemonのresource leaseとPWM handleを統合する。
4. [ ] 30日検証環境から分離した実機channelと測定器を確定する。
5. [ ] overlay、export、権限、safe-state配備手順をPrivate運用正本へ追加する。
6. [ ] logic analyzerで要求値と実測値を比較する。
