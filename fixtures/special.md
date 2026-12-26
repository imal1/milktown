# 方程与图解

行内公式 $E=mc^2$ 与一般文字在同一行。水分子 H~2~O 和 x^2^、==高亮==、:sparkles:。

$$
\int_{-\infty}^{+\infty} e^{-x^2}\,\mathrm{d}x = \sqrt{\pi}
$$

## 工作流程

```mermaid
flowchart LR
  A[笔记] --> B{校对}
  B -->|通过| C[发布]
  B -->|修订| A
```

## 消息

```sequence
Alice->Bob: Hello
Bob-->Alice: Hi
```

## 流程图

```flow
st=>start: Start
e=>end: Done
op=>operation: Review
st->op->e
```

## 对话

```mermaid
zenuml
  Alice->Bob: Hello
```

<div style="text-align:center"><strong>备注</strong>　这些内容均可离线显示。</div>

```rust
fn main() {
    let n = 42;
    println!("{n}");
}
```

