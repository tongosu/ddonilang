// Host scheduling only. None of these trial values enter the world or the tape.
export const trial = Object.freeze({ batch: 6, lagSeconds: 1, slowFactor: 0.5, multiplayerDelay: 2 });

export class PlayClock {
  constructor({ madi_hz: rate }, { speed = 1, experiment = false, multiplayerTest = false } = {}) {
    if (!Number.isSafeInteger(rate) || rate <= 0 || !Number.isFinite(speed) || speed <= 0)
      throw new Error('작품의 초당 마디와 재생 배속을 확인하세요.');
    this.rate = rate;
    this.speed = speed;
    this.experiment = experiment;
    this.delay = multiplayerTest ? trial.multiplayerDelay : 0;
    this.pending = [];
    this.late = [];
    this.active = false;
  }
  begin(now, first) {
    this.origin = now;
    this.first = first;
    this.active = true;
  }
  position(now) {
    return this.first + Math.max(0, now - this.origin) * this.rate * this.speed / 1000;
  }
  enqueue(event, released, host, now) {
    const stamp = event.timeStamp;
    const arrival = !Number.isFinite(stamp) || stamp <= 0 || stamp > now;
    const wanted = this.active
      ? Math.floor(this.position(arrival ? now : stamp))
      : host.madi + Number(host.inFlight);
    const requested = wanted + (this.active ? this.delay : 0);
    const target = Math.max(requested, host.madi + Number(host.inFlight), this.pending.at(-1)?.target ?? 0);
    this.pending.push({ key: event.key, repeat: event.repeat, value: event.value, tap: event.tap, released, wanted, requested, target, arrival });
  }
  drain(madi, receive) {
    while (this.pending.length && this.pending[0].target <= madi) {
      const item = this.pending[0];
      receive(item, item.released);
      this.pending.shift();
      if (item.arrival) this.arrivalMadi = madi;
      if (madi > item.requested) this.late.push({ wanted: item.wanted, applied: madi, key: item.key, arrival: item.arrival });
    }
  }
  schedule(now, next) {
    const position = this.position(now);
    const backlog = Math.floor(position) - next;
    if (!this.slowed && backlog > this.rate * this.speed * trial.lagSeconds) {
      if (!this.experiment) return { stop: true };
      // Preserve due work and queued targets; only future wall time runs slower.
      this.first = position;
      this.origin = now;
      this.slowed = true;
      this.speed *= trial.slowFactor;
      return { slow: true, due: true, wait: 0 };
    }
    return { due: backlog > 0, wait: Math.max(0, (next + 1 - position) * 1000 / (this.rate * this.speed)) };
  }
}

// Convert the position on an explicit manipulation pad to the nearest allowed
// world value. Do not put pixels, camera position or display rounding in the tape.
function nearestWorldRaw(axis, numerator, denominator) {
  const low = BigInt(axis.min_raw), high = BigInt(axis.max_raw), step = BigInt(axis.step_raw);
  if (step <= 0n || high < low) throw new Error('세계 좌표의 범위와 간격을 확인하세요.');
  const offset = numerator < 0n ? 0n : numerator > denominator ? denominator : numerator;
  const spacing = step * denominator;
  const index = (2n * (high - low) * offset + spacing) / (2n * spacing);
  const value = low + step * index;
  return (value <= high ? value : low + ((high - low) / step) * step).toString();
}

export function worldRawAt(axis, ratio) {
  if (!Number.isFinite(ratio)) throw new Error('조작판의 크기와 위치를 확인하세요.');
  const scale = 1n << 53n;
  const fraction = BigInt(Math.round(Math.max(0, Math.min(1, ratio)) * Number(scale)));
  return nearestWorldRaw(axis, fraction, scale);
}

// Express each finite pixel coordinate in the same exact unit, 2^-1074.
// Subtract the origin and compare to the midpoint before dividing by the extent.
function pixelUnits(value) {
  if (!Number.isFinite(value)) throw new Error('조작판의 크기와 위치를 확인하세요.');
  const bits = new DataView(new ArrayBuffer(8));
  bits.setFloat64(0, value);
  const word = bits.getBigUint64(0);
  const exponent = (word >> 52n) & 0x7ffn;
  const fraction = word & ((1n << 52n) - 1n);
  const units = exponent === 0n ? fraction : ((1n << 52n) | fraction) << (exponent - 1n);
  return value < 0 ? -units : units;
}

export function padWorldPoint(axes, bounds, clientX, clientY) {
  if (!(bounds.width > 0 && bounds.height > 0)) throw new Error('조작판의 크기를 확인하세요.');
  const width = pixelUnits(bounds.width), height = pixelUnits(bounds.height);
  const x = pixelUnits(clientX) - pixelUnits(bounds.left);
  const y = pixelUnits(clientY) - pixelUnits(bounds.top);
  return [
    nearestWorldRaw(axes[0], x, width),
    nearestWorldRaw(axes[1], height - y, height),
  ];
}

export function timedInput(Base) {
  return class extends Base {
    timed() {
      return (this.clock?.active || this.clock?.pending.length)
        && !this.failure && !this.stopped && !this.stopping && !this.finishUncertain;
    }
    queueEvent(event, released, size) {
      const count = this.clock.pending.reduce((n, item) => n + (item.tap ? 2 : 1), this.events.length);
      if (count + size > this.maxEvents) {
        this.loseInput('사건 용량을 넘었습니다.');
        throw this.failure;
      }
      this.clock.enqueue(event, released, this, performance.now());
      return true;
    }
    receive(event, released = false) {
      if (!this.timed()) return super.receive(event, released);
      if (!this.keyToChannel.has(event.key)) return false;
      return this.queueEvent(event, released, 1);
    }
    receiveValue(channel, payload, timeStamp) {
      if (!this.timed()) return super.receiveValue(channel, payload);
      return this.queueEvent({key: channel, value: structuredClone(payload), timeStamp}, false, 1);
    }
    activateControl(channel, timeStamp) {
      if (!this.timed()) return super.activateControl(channel);
      return this.queueEvent({key: channel, tap: true, timeStamp}, false, 2);
    }
    async step() {
      if (!this.inFlight && !this.failure && !this.stopped)
        this.clock?.drain(this.madi, (event, released) => {
          if (event.value) return super.receiveValue(event.key, event.value);
          if (event.tap) return super.activateControl(event.key);
          return super.receive(event, released);
        });
      return super.step();
    }
    checkPending() {
      if (this.clock?.pending.length && !this.failure)
        throw new Error('남은 입력까지 한 마디씩 진행한 뒤 기록하세요.');
    }
    async seal() { this.checkPending(); return super.seal(); }
    async stopRecording() { this.checkPending(); return super.stopRecording(); }
  };
}
