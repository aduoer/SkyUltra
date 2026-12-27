# Rattle（Open Rattle）Windows 目标编程速查手册

> 面向：后续给 Skypro Windows 版写 Rattle 代码的线程。
>
> **事实基准**：`D:\Programming\Code\SkyUltra\rattle-probe\bundle\`（可用的 Windows 版 Rattle 工具链，2026-12-26 在现场本机复核）。文档只读参考在 `rattle-probe\docs-ref\`、`rattle-probe\work\`（探针与负例）与 `rattle-probe\bundle\reference\`。
>
> 标注约定：**【实测】**＝本手册作者在本机用 bundle 里的 `rattle.exe` 重新构建/运行过；**【探针】**＝`rattle-probe/work/` 里已有 `.exe` 并现场重跑过；**【文档】**＝只读文档或 bundle 源码里写明、本次未重跑；**【未验证】**＝本次没跑到，别当成结论。
>
> 所有路径均相对仓库根 `D:\Programming\Code\SkyUltra\`。

---

## 0. 30 秒上手

```
# 在 rattle-probe/work/ 下
bash b.sh hello          # hello.rt -> hello.exe，BUILD_EXIT=0
./hello.exe              # 输出 hello
```

```rust
// hello.rt
#![dialect(Rust)]
fn main() { println!("hello"); }
```

三个必须记住的规则：

1. 每个 `.rt` 第一行写 `#![dialect(Rust)]`。不写＝plain Rattle，`--unproved` 下**没有**越界/溢出检查（实测：无头文件的 `v[9]` 直接读出垃圾值 347，不 panic；加了 dialect 头才按预期 panic）。
2. 编译命令必带 `--unproved --baseline --target x86_64-windows` 和整串 std 库参数（见 §1，照抄 `b.sh`）。
3. Windows API 只有 **92 个白名单函数**能直接 `unsafe extern "win64"` 调用；其余一律走 `GetProcAddress`（§4.2）或 `--image` DLL（§4.3）。

---

## 1. 构建命令行

### 1.1 工具链布局

| 路径 | 内容 |
|---|---|
| `rattle-probe/bundle/build/rattle.exe` | 编译器本体（PE32+，54.7 MB）。**必须与 `rattle_host.dll` 同目录**——实测把 `rattle.exe` 单独拷走后连 `--print target-list` 都起不来（Git Bash 报 `EXIT=127`，即 `STATUS_DLL_NOT_FOUND`）。依据：`docs-ref/rattle_docs_windows.md` 第 5 步。 |
| `rattle-probe/bundle/build/rattle_host.dll` | 编译器的 Rust 半边（AnTT facade），由 `rattle.exe` 导入。 |
| `rattle-probe/bundle/build/std/` | 已构建好的 std 7 个 crate 的产物：`NAME.interface` / `NAME.codegen-interface` / `NAME.object`（21 个文件）。 |
| `rattle-probe/bundle/reference/lib/std/src/` | std 源码（含 `os/windows/*.rt` 全部 Windows 声明，见 §3、§6）。 |
| `rattle-probe/bundle/reference/progs/` | 8 个官方测试程序（`bank` `rpn` `word_frequency` `fraction_arithmetic` …），是 dialect(Rust) 的写法样例。 |
| `rattle-probe/work/lib/` | 把 `bundle/build/std/*` 改名后的“已构建 std 库”：`NAME.interface→NAME.rti`、`NAME.codegen-interface→NAME.rtc`、`NAME.object→NAME.rto`（实测 `cmp` 三者与 `bundle/build/std/` 逐字节一致）。 |
| `rattle-probe/work/b.sh` | 现成的构建脚本。 |
| `rattle-probe/work/*.rt` | 10 个探针（`hello` + 9 个 `probe_*.rt`：`probe_io`、`probe_threads`、`probe_pipe`、`probe_strings`、`probe_procaddr`、`probe_createproteam`、`probe_image`、`probe_image2`、`probe_stdc_ok`）+ 4 个负例 `refuse_*.rt`（`refuse_gettick`、`refuse_externc`、`refuse_msgbox`、`refuse_createwin`）。除 `probe_stdc_ok.rt`（`extern "C"` 缺 `--image`，构建被拒）外均有可运行的 `.exe`。 |
| `rattle-probe/work/probe_dll.rs` / `probe_dll2.rs` | `--image` 用的 Rust DLL 源码 + 编译命令注释。 |

std 库产物的改名方法（来自 `docs-ref/rattle_docs_windows.md` 第 67–78 行的 PowerShell，Linux/bash 等价）：

```bash
# 从 bundle/build/std 生成 work/lib（就是 work/lib 的来历，实测与 bundle/build/std 内容一致）
mkdir -p work/lib
for n in core os access heap global alloc std; do
  cp bundle/build/std/$n.interface         work/lib/$n.rti
  cp bundle/build/std/$n.codegen-interface work/lib/$n.rtc
  cp bundle/build/std/$n.object            work/lib/$n.rto
done
```

### 1.2 `work/b.sh` 原文与参数含义

```bash
#!/usr/bin/env bash
# usage: b.sh NAME  -> builds NAME.rt to NAME.exe
set -o pipefail
cd /d/Programming/Code/SkyUltra/rattle-probe/work
N="$1"; shift
../bundle/build/rattle.exe build --unproved --baseline --target x86_64-windows \
  --library-crates core,os,access,heap,global,alloc,std --crate-name app --output "$N.exe" \
  core=lib/core.rti os=lib/os.rti access=lib/access.rti heap=lib/heap.rti global=lib/global.rti alloc=lib/alloc.rti std=lib/std.rti \
  "app=$N.rt,core,os,access,heap,global,alloc,std" "$@"
echo "BUILD_EXIT=$?"
```

（`b.sh` 始终在 `rattle-probe/work/` 里工作，所以参数里全是相对路径。构建成功时 rattle 只打印一行
`note: this build checks no proof, and nothing models Windows, so nothing about this program is proved`，
`BUILD_EXIT=0`；失败时打印 `error: ...`，`BUILD_EXIT=1`。）

| 位置 | 选项 | 含义（出处：`docs-ref/rattle_docs_windows.md` 选项表 + `rattle.exe --help` + 实测） |
|---|---|---|
| 步骤 | `build` | 编译并链接一个程序（「compile these crates and link them, with no proofs」）。Windows 上 `build` 是自带 PE 链接器的。 |
| 必带 | `--unproved` | `build`/`link`/`archive` 必须有；不跑证明、不产出 verdict。Windows 上任何证明步骤都会拒绝 `--target x86_64-windows`。 |
| 必带二选一 | `--baseline` 或 `-O3` | 两者之一必须给，因为 dev 构建在 Windows 上还不产出代码。`-O3` 需要 `NAME.rtb` 的 bodies 文件，而 `bundle/build/std` 没有 → **当前 bundle 只能用 `--baseline`**（实测 `-O3` 报 `error: can't read lib/core.rtb: No such file or directory`）。 |
| 必带 | `--target x86_64-windows` | 目标。所有 `rattle` 的默认目标是 `x86_64-linux`（实测去掉后报 `the program calls foreign code through ProcessPrng, so it needs an --image`，很误导）。在 `.rs` 文件里 `cfg(windows)`、`cfg(target_os = "windows")` 成立。`--print target-list` 实测输出：`x86_64-linux` / `x86_64-windows` / `wasm32-unknown-unknown`。 |
| `--library-crates core,os,access,heap,global,alloc,std` | 声明哪些是标准库 crate（可声明 intrinsics/syscalls/lang items）。顺序与依赖列表保持一致。 |
| `--crate-name app` | 主 crate 名字，这里固定叫 `app`。 |
| `--output NAME.exe` | 输出 PE 文件。 |
| `core=lib/core.rti ...` | 每个已构建的依赖 crate 一行：`名字=.rti 路径`。`.rti` 旁边的 `.rtc`、`.rto` 会被自动找（「for a crate that is already built, ROOT is the .rti beside its other files」）。 |
| `app=NAME.rt,core,os,access,heap,global,alloc,std` | `crate=root.rt,依赖1,依赖2,...`。根文件是第一项，后面逐个列依赖。 |
| 追加 `"$@"` | 额外参数都放在最后。实测把 `--image probe_dll.dll` 追加在这里即可：`bash b.sh probe_image2 --image probe_dll.dll`。 |

### 1.3 常用变体

```bash
# ① 普通 exe
bash b.sh hello

# ② 带 --image（DLL 导出函数，见 §4.3）
bash b.sh probe_image2 --image probe_dll.dll

# ③ 直接手敲完整命令（不在 work 目录时）
/d/Programming/Code/SkyUltra/rattle-probe/bundle/build/rattle.exe build \
  --unproved --baseline --target x86_64-windows \
  --library-crates core,os,access,heap,global,alloc,std --crate-name app --output hello.exe \
  core=lib/core.rti os=lib/os.rti access=lib/access.rti heap=lib/heap.rti global=lib/global.rti alloc=lib/alloc.rti std=lib/std.rti \
  "app=hello.rt,core,os,access,heap,global,alloc,std"
```

被拒绝的组合（全部【实测】，原文报错）：

| 情况 | rattle 报错 |
|---|---|
| `-O3` 但缺 `.rtb` | `error: can't read lib/core.rtb: No such file or directory (os error 2)` |
| `--incremental` 或 `--watch` | ``error: `build --target x86_64-windows` takes neither `--incremental` nor `--watch` yet, which patch an ELF file`` |
| 用 `extern "C"` 调 Windows 函数但没给 `--image` | ``error: the program calls C code through `GetTickCount`, and a Windows program calls only `extern "win64"` functions, and functions that an `--image` has`` |
| 调用了不在白名单的 `extern "win64"` 函数 | ``error: the program imports `GetTickCount` from Windows, which is not in the list of functions that it may import`` |
| `--image` 的 DLL 缺少被调用的导出 | ``error: dll2.dll lacks `rattle_tick`, so build it again with the functions that this program's `extern "C"` declarations and shims name`` |
| 忘了 `--target x86_64-windows` | ``error: the program calls foreign code through `ProcessPrng`, so it needs an `--image` ``（默认 Linux 目标的报错） |
| 可执行文件正在运行时重构建 | 文档：Windows 不允许覆盖正在运行的 exe，构建停止并点名该文件（`docs-ref/rattle_docs_windows.md` 末段）。【文档】 |

`rattle.exe --help` 还列出其他步骤（`interface`、`codegen-interface`、`bodies`、`object`、`link`、`lint`、`expand`…）与选项（`--whole-program`、`--fuel`、`--edition`、`--env`、`--lossy-casts`、`--feature` 等，见 `rattle.exe --help`）。日常写应用只用 `build`。
**`-g` / `--debug-info` 在 Windows 上被拒绝**（`docs-ref/REFERENCE.md` §What is missing：「A proved build, --incremental, --watch, --image and Windows refuse -g」）【文档】。

`b.sh` 每次都是全新构建（不增量）；修改 `.rt` 后直接重跑 `b.sh` 即可。

---

## 2. 语言入门（dialect(Rust)，以官方样例与 bundle 实测为准）

> 出处：`docs-ref/REFERENCE.md` §Starting with no proofs、§The language、§What is missing；`bundle/reference/progs/*/main.rt`（8 个官方样例）；本手册 §2.9 列出的实测片段。

### 2.1 文件结构与 dialect

- 一个 crate 只有一个根文件（`app=NAME.rt`）；`use` 可以指向 `std::...`、`core::...`、`crate::...`。
- **`.rt` 文件顶部写 `#![dialect(Rust)]`** 才进入 Rust 方言：溢出、越界索引会 panic，浮点可以是 NaN，所有声明类型自动可 `Drop`（`REFERENCE.md` §Starting with no proofs）。
- `.rs` 文件天然属于这个方言（不用写属性），也可以作为 crate 根（实测 `app=hr.rs` 正常构建运行）。本手册统一用 `.rt` + 头属性。
- 不写这个头的后果【实测】：`let v = vec![1u32,2,3]; println!("{}", v[9]);` 构建通过，运行时打印 `347`（垃圾值），**不 panic**——因为 `--unproved` 跳过证明、plain Rattle 又没有运行时检查。写业务代码请一律加 `#![dialect(Rust)]`。

### 2.2 函数、结构体、枚举、match、模块

```rust
#![dialect(Rust)]

mod sub;                       // 同目录 sub.rt；Windows 目标会用 sub.windows.rt 顶替（见下）

#[derive(Debug, Clone, Copy, PartialEq)]
struct Fraction { num: i64, den: i64 }

#[derive(Debug)]
enum Token {
    Number(i64),
    Plus,
    Minus,
}

fn tokenize(input: &str) -> Result<Vec<Token>, String> {
    input
        .split_whitespace()
        .map(|word| match word {
            "+" => Ok(Token::Plus),
            "-" => Ok(Token::Minus),
            _ => word.parse().map(Token::Number).map_err(|e| format!("bad token '{word}': {e}")),
        })
        .collect()
}

fn main() -> u8 {                    // main 可以返回 () 也可以返回 u8 退出码
    println!("hello {}", sub::hi());
    0
}
```

出处：`bundle/reference/progs/rpn/main.rt`、`fraction_arithmetic/main.rt`、`word_frequency/main.rt`、`docs-ref/repo/examples/src_exit_code.rt`（`fn main() -> u8 { 7 }`）。

**`NAME.windows.rt` 规则**（`REFERENCE.md` §A crate）与实测差异：

- 规则原文：Windows 目标下，`NAME.windows.rt` 在 `NAME.rt` 存在或只存在它时顶替 `NAME.rt`；**但 crate 的根文件与 `#[path]` 不会被替换**。
- 【实测】根文件 `app=hw.rt`：`hw.rt` + `hw.windows.rt` 并存时运行的是 `hw.rt`；只放 `hw.windows.rt` 报 `can't read hw.rt`。
- 【实测】子模块 `mod sub;`：`sub.rt` + `sub.windows.rt` 并存时，Windows 目标用的是 `sub.windows.rt`（输出 `from sub.windows.rt`）。
- 结论：想按平台分文件，只能用在**子模块**上；crate 根要分支就自己建子模块或运行时判断。想只遵守 Windows 的另一条路：`#![targets("x86_64-windows")]`（`REFERENCE.md`，【未验证】）。

### 2.3 控制流

`if` / `else if` / `else`、`match`（带守卫、`|` 或模式）、`while`、`loop`、`for x in iter`、`while let`、`if let`、`let ... else`、标签与 `break 'label value` 都是 Rust 写法。样例：

```rust
if let Some(longest) = words.iter().max_by_key(|w| w.len()) {
    println!("Longest word: {longest}");
}
let (Some(right), Some(left)) = (stack.pop(), stack.pop()) else {
    return Err(format!("not enough operands for {token:?}"));
};
match token {
    Token::Divide if right == 0 => return Err("division by zero".into()),
    Token::Divide => left / right,
    Token::Number(_) => unreachable!(),
}
for (rank, entry) in counts.iter().take(5).enumerate() { /* ... */ }
```
（出处：`word_frequency/main.rt`、`rpn/main.rt`）

### 2.4 泛型、trait、impl

```rust
use std::fmt;

trait Area { fn area(&self) -> f64; }

#[derive(Debug, Clone, Copy)]
struct Rect { w: f64, h: f64 }

impl Area for Rect { fn area(&self) -> f64 { self.w * self.h } }

fn print_area<T: Area + fmt::Debug>(x: &T) { println!("{:?} -> {:.1}", x, x.area()); }

impl fmt::Display for Fraction {           // impl Trait for 类型
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.num, self.den)
    }
}
impl std::error::Error for BankError {}     // 空实现
impl Bank {                                 // 固有实现：&mut self / Self {..} 均可
    fn open(&mut self, owner: &str, cents: u64) -> u32 { /* ... */ }
    fn transfer(&mut self, from: u32, to: u32, cents: u64) -> Result<(), BankError> { /* ... */ }
}
```
（出处：`bundle/reference/progs/bank/main.rt`、`fraction_arithmetic/main.rt`；§2.8 实测片段里 `trait Area` + 泛型函数编译运行通过）

`impl Add for Fraction { type Output = Fraction; fn add(self, other: Fraction) -> Fraction { .. } }` 运算符重载也可用（`fraction_arithmetic/main.rt`）。

### 2.5 Option / Result / 错误处理

- `Option<T>`、`Result<T, E>`、`?`、`.ok_or(...)`、`.map_err(|e| ...)`、`.and_then(...)`、`Ok(())`、`Err(...)`。
- `main` 可返回 `Result<(), Box<dyn std::error::Error>>`（`bank/main.rt`）。
- 默认 `Vec<T>`、`String` 等可用；`HashMap`/`BTreeMap` 可用（§2.7 实测）。
- 自定义错误实现 `std::error::Error` + `impl fmt::Display` 后可 `?` 进 `Box<dyn Error>`。

```rust
fn account_mut(&mut self, id: u32) -> Result<&mut Account, BankError> {
    self.accounts.iter_mut().find(|a| a.id == id).ok_or(BankError::NoSuchAccount(id))
}
fn transfer(&mut self, from: u32, to: u32, cents: u64) -> Result<(), BankError> {
    self.account_mut(to)?;
    let source = self.account_mut(from)?;
    if source.cents < cents {
        return Err(BankError::InsufficientFunds { needed: cents, available: source.cents });
    }
    source.cents -= cents;
    self.account_mut(to)?.cents += cents;
    Ok(())
}
```
（出处：`bundle/reference/progs/bank/main.rt`）

### 2.6 const / static

```rust
const N: usize = 3;
static COUNTER: AtomicU32 = AtomicU32::new(0);   // 实测可用（在 build 步骤里不需要额外规则）
#[thread_local] static SEEN: AtomicU32;          // 官方回调样例 callbacks_src_ctrl.rt
static DONE: AtomicU32 = AtomicU32::new(0);       // probe_createproteam.rt
```
- `static mut X: u32 = 0;` 在 `.rt` + `dialect(Rust)` 下**实测可编译运行**（§2.8）。
- `union U { a: u32, b: f32 }` **实测可编译运行**。
- 文档（`REFERENCE.md` §A crate）：「A constant or a static that calls the library, such as `AtomicUsize::new(0)` or `size_of`, needs `const_eval = True` in its crate's rule. So does a `thread_local!`.」——那是 Bazel rule 属性；我们用 `rattle build` 直接构建，实测无需额外设置（`probe_createproteam.rt` 的 `static DONE: AtomicU32 = AtomicU32::new(0)` 正常）。
- `#[thread_local]` 静态在回调里也能用（`docs-ref/repo/examples/callbacks_src_ctrl.rt`）【文档】。

### 2.7 集合

| 类型 | 状态 | 依据 |
|---|---|---|
| `Vec<T>`、`String`、`&str`、数组 `[T; N]` | 【实测】可用 | `probe_strings.rt`、`langcheck`（§2.8） |
| `HashMap<K, V>`、`HashSet`、`BTreeMap`、`BTreeSet`、`VecDeque`、`BinaryHeap`、`LinkedList` | 【实测】`HashMap`/`BTreeMap` 可用（含 `.entry().and_modify().or_insert()`、`.get()`、遍历）；其余见 `std/src/collections.rt` 的 `pub use` | `std/src/collections.rt` |
| `format!` 的 `{:?}`、迭代器 `.map/.filter/.filter_map/.collect/.sum/.count/.enumerate/.take/.find/.max_by_key` | 【实测】可用 | 样例程序 + `langcheck` |

### 2.8 实测代码与输出（可直接抄）

```rust
// langcheck.rt —— 实测 BUILD_EXIT=0，EXIT=0
#![dialect(Rust)]
use std::collections::{HashMap, BTreeMap};
use std::sync::atomic::{AtomicU32, Ordering};

const N: usize = 3;
static COUNTER: AtomicU32 = AtomicU32::new(0);

trait Area { fn area(&self) -> f64; }
#[derive(Debug, Clone, Copy)]
struct Rect { w: f64, h: f64 }
impl Area for Rect { fn area(&self) -> f64 { self.w * self.h } }

fn print_area<T: Area + std::fmt::Debug>(x: &T) { println!("{:?} -> {:.1}", x, x.area()); }

fn add(a: i32, b: i32) -> Result<i32, String> {
    if b < 0 { Err("neg".into()) } else { Ok(a + b) }
}

fn main() -> u8 {
    let r = Rect { w: 2.0, h: 3.0 };
    print_area(&r);
    let mut m: HashMap<String, u32> = HashMap::new();
    m.insert("a".to_string(), 1);
    m.insert("b".into(), 2);
    m.entry("a".to_string()).and_modify(|v| *v += 10).or_insert(0);
    println!("hash len {} a={:?}", m.len(), m.get("a"));
    let mut bt = BTreeMap::new();
    bt.insert(3, "three"); bt.insert(1, "one");
    for (k, v) in &bt { println!("bt {} {}", k, v); }
    let v: Vec<i32> = (0..N as i32).map(|x| x * x).collect();
    println!("vec {:?} sum {}", v, v.iter().sum::<i32>());
    match add(1, -2) { Ok(x) => println!("ok {x}"), Err(e) => println!("err {e}") }
    COUNTER.fetch_add(1, Ordering::SeqCst);
    let s = format!("c={} {:.2} {:04}", COUNTER.load(Ordering::SeqCst), 1.0/3.0, 7);
    println!("{}", s);
    let opt: Option<u8> = None;
    if let Some(x) = opt { println!("{}", x); } else { println!("none"); }
    let text = "héllo 世界";
    println!("chars {} bytes {}", text.chars().count(), text.len());
    0
}
```
实测输出：
```
Rect { w: 2.0, h: 3.0 } -> 6.0
hash len 2 a=Some(11)
bt 1 one
bt 3 three
vec [0, 1, 4] sum 5
err neg
c=1 0.33 0007
none
chars 8 bytes 13
```

其它实测通过的小片段（全部 `BUILD_EXIT=0`）：
- `f_staticmut.rt`：`static mut X: u32 = 0;` + `unsafe { X = 1; }` → 打印 `1`。
- `f_union.rt`：`union U { a: u32, b: f32 }` + `unsafe { u.a }` → 打印 `1`。
- `f_macro.rt`：自定义 `macro_rules! twice { ($x:expr) => { $x + $x }; }`、`enum Shape { Circle(f64), Rect { w: f64, h: f64 } }` + `match` → 打印 `twice 42` / `area 8`。
- `hw.rt`/`hw.windows.rt`/`sub.windows.rt`：见 §2.2。
- `hr.rs`（无头属性的 `.rs`）：`fn main() { println!("from hr.rs"); }` → 打印 `from hr.rs`。

### 2.9 字符串、格式化、UTF-8 / UTF-16

【探针】`work/probe_strings.rt` 实测输出：
```
println: 中文 测试 🚀 café
len_bytes=24 chars=12 utf16_units=13
WriteConsoleW ok=0 written=0 (0 when stdout is a pipe)
format 7 0042 3.14
```
`eprintln!` 同样输出到 stderr（探针 stderr 捕获到同一行）。

- 字符串字面量是 UTF-8；`s.len()` 是字节数，`s.chars().count()` 是字符数，`s.encode_utf16()` 得到 UTF-16 单元迭代器。`s.as_bytes()`、`b"..."` 字节串、`c"GetTickCount"` C 字符串（零结尾 `*const u8`/`*const i8`，`probe_procaddr.rt` 里 `c"GetTickCount".as_ptr() as *const u8`）都可用。
- 格式化：`{}` `{:?}` `{:.2}` `{:04}` `{:<8}` `{:>8}`、`{变量名}` 内联捕获、`"#".repeat(n)`、`"a,b".split_whitespace()`、`.join(", ")`、`.trim()`、`.to_lowercase()`、`.parse::<i64>()`（`word_frequency` / `bank` 样例）。
- **Win32 的 W 函数要 UTF-16 零结尾**，写一个小工具（【探针】`probe_procaddr.rt` 原样）：

```rust
fn wide(s: &str) -> Vec<u16> {
    let mut v: Vec<u16> = s.encode_utf16().collect();
    v.push(0);
    v
}
// 用法：let k32 = wide("kernel32.dll"); unsafe { LoadLibraryExW(k32.as_ptr(), core::ptr::null_mut(), 0) }
```

- 也可以直接 `use std::os::windows::ffi::OsStrExt;` 拿 `OsStr::encode_wide`（`std/src/os/windows/ffi.rt`）；或者 `bundle/.../wide.rt` 的 `to_wide(&[u8]) -> Result<Vec<u16>, u16>` / `from_wide_lossy(&[u16]) -> Vec<u8>`【文档】。
- 控制台 vs 管道：`std` 自己分流（`std/src/os/windows/streams.rt`：console 用 `ReadConsoleW`/`WriteConsoleW`，否则 `ReadFile`/`WriteFile`）。直接调 `WriteConsoleW` 在 stdout 被重定向时返回 0（探针实测）。

### 2.10 panic 行为

【实测】`f_panic.rt`（带 `#![dialect(Rust)]`，`vec![1u32,2,3]` 后 `v[9]`）：

```
stdout: before 1
stderr: panicked at f_panic.rt:5:20:
        index out of bounds: the len is 3 but the index is 9
shell:  Illegal instruction   ./f_panic.exe  (EXIT=132)
```

- Windows 上 panic 以异常 `0xC000001D` 结束进程（Git Bash 显示 132 / SIGILL），**不 unwind、不跑析构**（`REFERENCE.md` §A panic aborts）。
- 消息格式：`thread 'NAME' panicked at FILE:LINE:COL:`（主线程 NAME 是 `main`，无名线程 `<unnamed>`）；`core` 自身 panic（越界、`Option::unwrap`、溢出）打印 `panicked at FILE:LINE:COL:` 且**没有**线程名；无位置时 `panicked: MESSAGE`。
- `panic!` / `assert!` 的消息只在 “unconfined” crate 里打印；`expect` / `unwrap` 也只在那里显示值（`REFERENCE.md` §A panic aborts）。【文档】——所以别指望默认 `assert!` 给你详细文字，回退路径要自己 `println!` 或检查返回值。
- 栈溢出、堆耗尽、线程创建被拒：以 `0x80000003` 结束，**stderr 什么都不打印**（`REFERENCE.md`）。线程方面实测 `thread::spawn` 正常（§3.3）。
- 写回调时 panic 同样直接终止进程，并且“有些 Windows 调用（如 window procedure）会捕获异常继续跑；runtime 不做防护”（`docs-ref/repo/rattle_compiler_backend_windows_src_enter.rt` 注释）【文档】。

### 2.11 语言里缺什么（照抄 `docs-ref/REFERENCE.md` §What is missing 与实测对照）

来源：`rattle-probe/docs-ref/REFERENCE.md` §What is missing（bundle 中无 GUIDE.md；该节与官方 GUIDE 的 “What is missing” 同源）；`rattle-probe/docs-ref/rattle_docs_windows.md` §What is missing。

| 条目 | 文档说法 | 本次实测 |
|---|---|---|
| 128 位 `repr` 的 enum | 无 | 【未验证】 |
| `asm!` / `core::arch` | 无 | 实测报 ``error: no macro named `asm` is in scope`` |
| 过程宏 / build script | 无 | 【未验证】 |
| 包管理器（索引+依赖解析） | `cargo rattle` 能打包成归档，但没有完整包管理器 | 本次不使用，只用 `build` |
| `GlobalAlloc`、`#[link]`、非 `extern "C"` 的 extern 块里的 static | 被拒绝 | 实测 `#[link(name="kernel32")]` 在 `.rt` 里报 ``error: this isn't in the list of Windows functions that a program may import; a block for the DLL of `--image` has no `link` `` |
| 非 ASCII 标识符 | 只支持 ASCII 字母数字下划线 | 【未验证】 |
| `repr(packed)` | `REFERENCE.md` §Other rules 说支持 packed，但字段对齐超过 packed 允许时被拒 | 实测 `#[repr(C, packed)] struct P { a: u8, b: u32 }` 报 `error: a field that is aligned to more than its struct's `packed` allows isn't supported yet` |
| `static mut` / `union` | 未在 REFERENCE 的 missing 清单里 | 实测**可编译运行**（`.rt` + dialect(Rust)） |
| 标准库缺口 | 无 `Command` 起进程；`Vec`/`Box`/`BinaryHeap` 带分配器而 `String`、map、`VecDeque`、`Rc`、`Arc` 不带；`os::linux` 只覆盖部分 syscall | `std::process::Command::output()` 实测返回 `Error { kind: Unsupported, message: "starting a process is not supported yet" }` |
| 库的契约/命名 | 大多数 std 方法没有契约（所以即使将来证明也证不了依赖它们的断言） | — |
| 反汇编/调试 | 无可 unwind 的表；`rattle build -g` 只给函数级行表；**Windows 拒绝 `-g`** | 【文档】 |
| 大型泛型类型的构建期检查 | 没有；过深/自含类型可能编译通过、运行时 abort | 【文档】 |
| Windows 证明 | **完全没有**；`--unproved` 必需；Windows 目标没有 verdict | 实测每次构建都打印 `note: this build checks no proof...` |

---

## 3. Windows 目标下 std 实际 API 表面

### 3.1 模块总览

`std/src/lib.rt` 的公开模块（bundle 源码）：`alloc` `any` `backtrace` `borrow` `boxed` `collections` `env` `error` `ffi` `fmt` `fs` `io` `lang` `net` `object` `os` `panic` `path` `pin` `prelude` `process` `rc` `rt` `signal` `slice` `slot` `string` `sync` `task` `third_party` `thread` `time` `vec`。

Windows 专有入口在 `std::os::windows`（`std/src/os.windows.rt` 在 Windows 目标下取代 `os.rt`，只是多了一行 `pub mod windows;`；`std/src/os/windows.rt` 的 `pub mod` 列表）：

| 模块 | 是什么 | 出处 |
|---|---|---|
| `std::os::windows::kernel32` | 67 个 kernel32 函数声明 + 文档（**白名单主体**，§6.1） | `std/src/os/windows/kernel32.rt` |
| `std::os::windows::ws2_32` | 22 个 Winsock 函数（§6.2） | `std/src/os/windows/ws2_32.rt` |
| `std::os::windows::iphlpapi` | `GetNetworkParams`、`GetAdaptersAddresses` | `std/src/os/windows/iphlpapi.rt` |
| `std::os::windows::bcryptprimitives` | `ProcessPrng(data: *mut u8, size: usize) -> Bool` | `std/src/os/windows/bcryptprimitives.rt` |
| `std::os::windows::types` | `Handle = usize`、`Bool = i32`、`Socket = usize`、`FileTime`、`Overlapped`、`ByHandleFileInformation`、`WsaData`、`PollFd`、`SockAddrIn` 等 | `std/src/os/windows/types.rt` |
| `std::os::windows::consts` | 172 个常量：`INFINITE`、`INVALID_HANDLE_VALUE`、`STD_*_HANDLE`、`WAIT_OBJECT_0`、`GENERIC_READ`、`CREATE_ALWAYS`、`FILE_FLAG_*`、`FILE_BEGIN`、`ERROR_*` 等 | `std/src/os/windows/consts.rt` |
| `std::os::windows::fs` | `symlink_file(original, link) -> io::Result<()>`、`symlink_dir(...)`（Rust 同签名） | `std/src/os/windows/fs.rt` |
| `std::os::windows::io` | `RawSocket = u64`、`trait AsRawSocket { fn as_raw_socket(&self) -> RawSocket }`（为 `TcpListener/TcpStream/UdpSocket` 实现）、`io::Error::last_os_error()`（文档：给 Winsock 调用取错误） | `std/src/os/windows/io.rt` |
| `std::os::windows::ffi` | `EncodeWide<'a> = Units<'a>`、`trait OsStrExt { fn encode_wide(self) -> EncodeWide }` | `std/src/os/windows/ffi.rt` |
| `std::os::windows::wide` | `to_wide(&[u8]) -> Result<Vec<u16>, u16>`、`from_wide_lossy(&[u16]) -> Vec<u8>`、`Units` 迭代器 | `std/src/os/windows/wide.rt` |
| `files` `net` `streams` `dirs` `env` `threads` `paths` `handle` `error` | std 内部把 Linux 系统调用层缝到 Win32 的实现（`areas.txt` 的“缝”），应用层不要直接依赖 | 各文件头注释 |

直接用 `std::os::windows::kernel32::*` 的官方写法见 `docs-ref/repo/examples/imports_src_args.rt`：

```rust
use std::os::windows::kernel32::{CloseHandle, CreateFileW, ReadFile, SetFilePointerEx, WriteFile};
use std::os::windows::types::Handle;
const GENERIC_READ_WRITE: u32 = 0xC000_0000;
const CREATE_ALWAYS: u32 = 2;
const DELETE_ON_CLOSE: u32 = 0x0400_0000 | 0x80;
// ...
let file: Handle = unsafe {
    CreateFileW(name.as_ptr(), GENERIC_READ_WRITE, 0, core::ptr::null_mut(), CREATE_ALWAYS, DELETE_ON_CLOSE, 0)
};
```
注意：`std::os::windows::*` 里声明为 `pub fn` 的函数调用要 `unsafe {}`；`pub safe fn`（如 `GetLastError`、`SetLastError`、`Sleep`、`GetStdHandle`、`GetCurrentProcessId`、`GetCurrentProcess`、`ExitProcess`、`TlsAlloc`、`TlsGetValue`）可直接调用（`docs-ref/repo/examples/imports_src_each_dll.rt` 中 `SetLastError(1234); println!("{}", GetLastError());` 没有 unsafe）。

### 3.2 高层 `std` 实测结果

【探针】`work/probe_io.rt`（在临时目录重跑 `work/probe_io.exe`）实测输出：

```
fs::write ok
fs::read_to_string "hello file 世界\n" len=18 bytes=[104, 101, ..., 228, 184, 150, 231, 149, 140, 10]
File::create write_all=Ok(()) sync_all=Ok(())
metadata len=5 is_file=true
read_dir count=3
args=["C:\\...\\io\\probe_io.exe"]
PATH set=true cwd=Ok("C:\\...\\io")
temp_dir="C:\\...\\"
vars key count=136
raw stdout line
Command err Error { kind: Unsupported, message: "starting a process is not supported yet" }
TcpListener bound 127.0.0.1:26492
EXIT=0
```

| API | 实测 | 备注 |
|---|---|---|
| `std::fs::{write, read_to_string, remove_file, metadata, read_dir}` | 【探针】OK | 中文 UTF-8 正常；`read_dir` 迭代器返回 `count()` |
| `std::fs::File::{create, write_all, sync_all}`、`std::io::{Read, Write}` | 【探针】OK | `probe_io.rt` 含 `use std::io::{Read, Write}` |
| `std::io::stdout().write_all(..).flush()` | 【探针】OK | 二进制/文本直写 |
| `std::env::{args, var, current_dir, temp_dir, vars}` | 【探针】OK | `args[0]` 是 exe 完整路径；`temp_dir` 来自系统临时目录 |
| `std::net::TcpListener::bind` / `local_addr` | 【探针】OK | 完整 TCP 收发【未验证】（文档说 423 个程序测试中 416 通过，7 个已知失败见 §3.4） |
| `std::time::{Instant, Duration}` | 【探针】OK | `probe_threads.rt` 的 `t0.elapsed()`、`thread::sleep(Duration::from_millis(20))` |
| `std::thread::{spawn, Builder, available_parallelism, sleep}` | 【探针】OK | 见 §3.3 |
| `std::sync::{Arc, Mutex, Condvar}` + `atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering}` | 【探针】OK | 见 §3.3 |
| `std::collections::{HashMap, BTreeMap}` | 【实测】OK | §2.8 |
| `std::process::id()` | 【实测】OK | 打印 pid |
| `std::process::Command` | 【探针】`Err(Unsupported, "starting a process is not supported yet")` | 无法起子进程；需要时自己 FFI `CreateProcessW`（不在白名单 → §4.2/§4.3） |
| `println!` / `eprintln!` / `format!` | 【探针】OK | UTF-8 中文、emoji 正常 |

### 3.3 线程（重点）

【探针】`work/probe_threads.rt` 现场重跑输出（bundle 的实际行为）：

```
100 spawn+join sum=5050 ok=true in 4.5076ms
condvar pingpong mine=2000 theirs=2000
spawn Builder: Ok(Ok(42))
available parallelism: Ok(32)
EXIT=0
```

即：

```rust
#![dialect(Rust)]
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, Condvar};
use std::thread;
use std::time::{Duration, Instant};

fn main() -> u8 {
    let sum = Arc::new(AtomicU32::new(0));
    let mut hs = Vec::new();
    for i in 1..=100u32 {
        let s = sum.clone();
        hs.push(thread::spawn(move || { s.fetch_add(i, Ordering::SeqCst); }));
    }
    for h in hs { h.join().unwrap(); }
    println!("sum={}", sum.load(Ordering::SeqCst));

    let pair = Arc::new((Mutex::new(0u32), Condvar::new()));
    let other = pair.clone();
    let h = thread::spawn(move || {
        let mut n = 0u32;
        while n < 2000 {
            let mut g = other.0.lock().unwrap();
            while *g != 1 { g = other.1.wait(g).unwrap(); }
            *g = 0; n += 1; other.1.notify_all();
        }
        n
    });
    // 主线程同样循环 ……
    let theirs = h.join().unwrap();
    println!("condvar pingpong theirs={}", theirs);

    thread::sleep(Duration::from_millis(20));
    let named = thread::Builder::new().name("named".into()).spawn(|| 41 + 1);
    println!("spawn Builder: {:?}", named.map(|h| h.join()));
    println!("available parallelism: {:?}", thread::available_parallelism().map(|n| n.get()));
    0
}
```
（原文件 `work/probe_threads.rt`，含完整 ping-pong；上面略了主线程循环。）

⚠️ **文档与 bundle 的冲突**：`docs-ref/REFERENCE.md` §A panic aborts 写「For now a Windows executable has one thread: there `thread::spawn` always ends the process and `Builder::spawn` always gives `Err`」。但**本 bundle 的实测结果与之相反**：100 次 spawn/join 全部成功、Builder 返回 `Ok(Ok(42))`、`available_parallelism = Ok(32)`、Condvar ping-pong 2000 轮无死锁。以 **实测为准**（`docs-ref/` 可能是旧快照）；同时官方样例 `docs-ref/repo/examples/src_main_threads.rt`、`src_pingpong.rt`、`callbacks_src_thread.rt` 也按“线程可用”编写。仍属【未验证】的是高并发压力/长时间运行的稳定性。

- 线程收尾：`main` 返回即整个进程结束（`TerminateProcess`），不等其它线程（`src_main_threads.rt` 的测试就是验证这点）；`JoinHandle` drop 即 detach（`REFERENCE.md` §Threads）。
- `Mutex` 有 `Leveled` 变体用于证明死锁自由，但 Windows 上不做证明，普通 `Mutex<T>` 即可。
- `Atomic*` 用 `Ordering::SeqCst` 最稳（样例全用它）。

### 3.4 Windows 上 std 已知失败清单（官方文档）

`docs-ref/rattle_docs_windows.md` §What is missing（测量自 main 54f640de4）：441 个程序测试，18 个不跑（声明只支持 linux、链 C/Rust 代码或需要 signal）；423 个运行中 416 个符合预期，**7 个已知失败**：raw socket options、`read_vectored` of a pipe、`dup2` onto descriptors 1 and 2、`TcpStream::try_clone`、`UnixStream::pair`、file attributes。
另：`rattle_docs_windows.md` 说「Most system calls have no Windows body yet and answer `-38` (`ENOSYS`)」——但本 bundle 的 `std/src/os/windows/` 已经有 files/dirs/net/env/streams 等实现（`work/probe_io.rt` 的 fs/env/TCP 实际可用），所以以实测为准，不能照抄旧文档里的“大多 ENOSYS”。

---

## 4. FFI 两种模式

> 出处：`docs-ref/REFERENCE.md` §A crate（`safe` 的约束、`--image` 规则）；`docs-ref/repo/rattle_compiler_backend_abi_ffi_foreign_src_windows_known_imports.rt`（92 个白名单）；`docs-ref/repo/rattle_compiler_backend_windows_check_windows_imports.py`（白名单怎么生成）；`work/probe_*.rt` 实测代码。

### 4.1 模式 A：`unsafe extern "win64"`（白名单 92 个函数）

**声明与调用**

```rust
#![dialect(Rust)]

unsafe extern "win64" {
    fn CreatePipe(read_pipe: *mut usize, write_pipe: *mut usize, attributes: *mut u8, size: u32) -> i32;
    fn CloseHandle(h: usize) -> i32;
    fn GetLastError() -> u32;              // 非 safe：调用也要 unsafe
    // ...
}

fn main() -> u8 {
    let mut r: usize = 0;                  // HANDLE=usize
    let mut w: usize = 0;
    let ok = unsafe { CreatePipe(&mut r as *mut usize, &mut w as *mut usize, core::ptr::null_mut(), 4096) };
    println!("ok={} r={} w={}", ok, r, w);
    0
}
```

- 关键点：`unsafe extern "win64" { ... }` 块必须带 `unsafe`（不带报 `what an extern "C", extern "system", extern "win64" or extern "Rattle" block declares is assumed, so it must be unsafe`【实测】）。
- 在 user 自己写的块里，函数可以写 `safe fn` 让调用处免 `unsafe`；也可以直接用 `use std::os::windows::kernel32::X;` 已有声明（§3.1）。
- **链接时检查白名单**：只检查程序**实际用到的**函数（文档：「the functions that its code reaches, not those that an object only declares」）。实测 `probe_procaddr.rt` 在 `extern "win64"` 里声明了 `FreeLibrary`（不在 92 个名单里）但没调用 → 构建成功；`refuse_gettick.rt` 调用了 `GetTickCount` → 构建失败：
  ``error: the program imports `GetTickCount` from Windows, which is not in the list of functions that it may import``。
  同理 `refuse_msgbox.rt`（`MessageBoxA`）、`refuse_createwin.rt`（`CreateWindowExW`）实测同样报错——**user32 函数一个都不在白名单**，GUI 相关、`SetWindowsHookExW`、`GetWindowDisplayAffinity`、`SendInput`、`CreateProcessW` 等全部不能直接调。
- 白名单怎么来：`windows_imports.py` 从 `library/std/src/os/windows/` 里每个 `unsafe extern "win64"` 块的 `pub fn` 生成（一个模块对应一个 DLL）。bundle 里的名单是 92 项：`kernel32.dll` 67、`ws2_32.dll` 22、`iphlpapi.dll` 2、`bcryptprimitives.dll` 1（§6.5 全表）。
- 文档：`extern "win64"` 的调用走 Microsoft x64 约定（前 4 个参数在 `rcx/rdx/r8/r9`，第 5 个起在栈上，留 32 字节 shadow space）——官方样例 `imports_src_args.rt` 注释；4 参数以内的调用 `probe_createproteam.rt` / `probe_pipe.rt` / `probe_procaddr.rt` 实测 OK。**>4 参数的 W 函数（CreateFileW 7 参数）** 由官方样例 `imports_src_args.rt` 覆盖，本次未在 bundle 里重跑【未验证】；写时直接照 `std::os::windows::kernel32` 的声明抄，参数类型/顺序别改。
- 一个坑：`std` 里 `CreateThread` 的 `start` 声明为 `usize`（`kernel32.rt`），而官方回调样例自己声明成 `extern "win64" fn(*mut u8) -> u32` 并直接传函数名。两种写法都出现过；要传 `extern "win64"` 函数指针就照 `callbacks_src_thread.rt` 自己写块（或 `worker as usize`，【未验证】能否强转）。

### 4.2 模式 B：`LoadLibraryExW` + `GetProcAddress` + `transmute`（任意 DLL 函数）

`LoadLibraryExW` 和 `GetProcAddress` 在白名单里（kernel32 最后两个）；用它们拿到地址后可调**任何**导出函数——白名单管不到运行期加载。实测代码（原样取自 `work/probe_procaddr.rt`，实测 `BUILD_EXIT=0` 且运行成功）：

```rust
#![dialect(Rust)]
use core::mem::transmute;

unsafe extern "win64" {
    fn LoadLibraryExW(name: *const u16, file: *mut u8, flags: u32) -> usize;
    fn GetProcAddress(module: usize, name: *const u8) -> usize;
    fn GetLastError() -> u32;
    fn FreeLibrary(m: usize) -> i32;    // 不在白名单但不调用 -> 不触发检查
}

fn wide(s: &str) -> Vec<u16> {
    let mut v: Vec<u16> = s.encode_utf16().collect();
    v.push(0);
    v
}

fn main() -> u8 {
    let k32 = wide("kernel32.dll");
    let user32 = wide("user32.dll");
    let h32 = unsafe { LoadLibraryExW(k32.as_ptr(), core::ptr::null_mut(), 0) };
    let hu32 = unsafe { LoadLibraryExW(user32.as_ptr(), core::ptr::null_mut(), 0) };
    println!("kernel32={} user32={} lasterr={}", h32, hu32, unsafe { GetLastError() });

    // 返回 u32 的简单函数
    let tick_addr = unsafe { GetProcAddress(h32, c"GetTickCount".as_ptr() as *const u8) };
    let tick: unsafe extern "win64" fn() -> u32 = unsafe { transmute(tick_addr) };
    if tick_addr != 0 {
        println!("GetTickCount = {}", unsafe { tick() });
    }

    // user32：6 参数（第 5、6 个走栈）——MessageBoxTimeoutW(hwnd, text, caption, type, lang, ms)
    let mb_addr = unsafe { GetProcAddress(hu32, c"MessageBoxTimeoutW".as_ptr() as *const u8) };
    if mb_addr != 0 {
        let mb: unsafe extern "win64" fn(usize, *const u16, *const u16, u32, u16, u32) -> i32 =
            unsafe { transmute(mb_addr) };
        let text = wide("Hello from Rattle on Windows!");
        let cap = wide("Rattle Win32 probe");
        let r = unsafe { mb(0, text.as_ptr(), cap.as_ptr(), 0x40, 0, 4000) };
        println!("MessageBoxTimeoutW returned {}", r);
    }
    0
}
```

【探针实测输出（现场重跑）】
```
kernel32 handle 140711875510272
user32 handle 140711868170240 (lasterr 14007)
GetTickCount via GetProcAddress = 38031890 (>0: true)
MessageBoxTimeoutW address nonzero: true
MessageBoxTimeoutW returned 1 (32000 = timeout)
MessageBoxW address nonzero: true (user32 loaded = GUI stack reachable)
```

要点与坑：

- `GetProcAddress` 的名字参数是**零结尾 ASCII/ANSI 字节串**，不是 UTF-16（`kernel32.rt` 注释）。Rattle 里用 `c"Name".as_ptr() as *const u8` 最省事。
- 函数指针类型：`unsafe extern "win64" fn(参数...) -> 返回值`；用 `core::mem::transmute(addr)` 转（`probe_procaddr.rt` 实测写法）。
- `LoadLibraryExW` 第 3 个参数：`kernel32.rt` 注释建议加载系统 DLL 时传 `LOAD_LIBRARY_SEARCH_SYSTEM32`（0x800），`flags=0` 会搜当前目录；`probe_procaddr.rt` 实测 `0` 也能加载 `kernel32.dll`/`user32.dll`（并返回 `GetLastError=14007` = `ERROR_SXS_KEY_NOT_FOUND`，无害，仅表示模块已加载过的搜索状态）。
- `GetProcAddress` 返回 0 表示该模块没有此导出——一定要判 0。
- `FreeLibrary` **不在** 92 个白名单里——所以实测 `probe_procaddr.rt` 声明了它但无法调用（一调用就会是 `not in the list` 报错）。`LoadLibraryExW` 加载的 DLL 可以不释放（进程退出自动回收），或让 `--image` DLL 导出一个 `extern "C" fn` 帮你 `FreeLibrary`。`GetLastError`/`SetLastError` 是每线程的，调用失败后立刻读。
- 这种方式**绕开了白名单**，但 rattle 不检查运行期拿到的东西：「what a program loads with it at run time is not checked」（`rattle_docs_windows.md`）。签名为你自己负责。
- 「A function that is `extern "win64"` may be given to Windows to call, as a thread's start routine (`CreateThread`), a console handler (`SetConsoleCtrlHandler`) or the callback of an `Enum...` function」（`REFERENCE.md` §A crate）——回调函数必须用 `extern "win64"`，不能用 `extern "C"`（链接会拒绝给 Windows 的指针）。

### 4.3 模式 C：`--image` DLL（Rust 写 DLL，Rattle 调其 `extern "C"` 导出）

**Rattle 侧**（`work/probe_image.rt`，实测构建/运行 OK）：

```rust
#![dialect(Rust)]
use std::env::args;   // 可选

unsafe extern "C" {
    fn rattle_tick() -> u32;
    fn rattle_add(a: u32, b: u32) -> u32;
}

fn main() {
    let t = unsafe { rattle_tick() };
    let s = unsafe { rattle_add(40, 2) };
    println!("rattle_tick (unix ms low 32) = {}", t);
    println!("rattle_add(40, 2) = {}", s);
}
```

`work/probe_image2.rt`（实测运行弹出 MessageBoxTimeoutW 3 秒自动关闭，返回 1）：
```rust
#![dialect(Rust)]
unsafe extern "C" { fn rattle_msgbox() -> i32; }
fn main() {
    let r = unsafe { rattle_msgbox() };
    println!("rattle_msgbox returned {}", r);
}
```

**Rust 侧 DLL**（`work/probe_dll.rs`，文件头注明编译命令 `rustc --crate-type cdylib -O probe_dll.rs -o probe_dll.dll`）：

```rust
#[no_mangle]
pub extern "C" fn rattle_tick() -> u32 {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap();
    (t.as_millis() & 0xffff_ffff) as u32
}
#[no_mangle]
pub extern "C" fn rattle_add(a: u32, b: u32) -> u32 { a.wrapping_add(b) }
#[no_mangle]
pub extern "C" fn rattle_msgbox() -> i32 {
    // 内部用 LoadLibraryW + GetProcAddress 调 user32!MessageBoxTimeoutW —— DLL 里不受 92 函数白名单限制
    // ...
}
```

**命令行**（在 `rattle-probe/work/` 下）：

```bash
# 1) 用 rustc 编 DLL（实测：本机 rustc 1.99.1，~/.cargo/bin/rustc.exe，Git Bash 里不在 PATH，要用全路径）
~/.cargo/bin/rustc.exe --crate-type cdylib -O probe_dll.rs -o probe_dll.dll

# 2) Rattle 构建（b.sh 追加 --image，实测 BUILD_EXIT=0）
bash b.sh probe_image  --image probe_dll.dll
bash b.sh probe_image2 --image probe_dll.dll

# 3) 运行
./probe_image.exe     # rattle_tick (unix ms low 32) = 2991543913 / rattle_add(40, 2) = 42
./probe_image2.exe    # rattle_msgbox returned 1
```

**规则与现象**（`docs-ref/REFERENCE.md` §A crate + 实测）：

- Rattle 侧声明用 `unsafe extern "C" { fn ...; }`；**没有 `--image` 就调用 → 链接失败**：`error: the program calls C code through rattle_add, and a Windows program calls only extern "win64" functions, and functions that an --image has`【实测】。
- 链接器读 DLL 导出表（只读，不加载不运行 DLL），按名字导入：**DLL 缺被调用的导出 → 构建失败**：`error: dll2.dll lacks rattle_tick, so build it again with the functions that this program's extern "C" declarations and shims name`【实测：用只导出 `rattle_msgbox` 的 `dll2.dll` 链 `probe_image.rt`】。
- 只声明不调用的 C 函数不导入；DLL 的其它导出不被使用（`REFERENCE.md`）。
- `extern "C"` 调用在 Windows 上按 Microsoft x64 约定走（与 Rust `extern "C"` 在 Windows 的约定一致）；`extern "win64"` 函数只能来自白名单，DLL 不能扩大白名单（`REFERENCE.md`）。
- DLL 的导入名是**文件名（不含目录）**：`--image C:\x\probe_dll.dll` 导入的是 `probe_dll.dll`；名字若是系统 DLL（白名单里那些）或 `api-ms-*`、`ext-ms-*` 开头会被拒绝（`REFERENCE.md`）。
- **运行时 DLL 必须放在 exe 旁边**（程序所在目录先于系统目录/当前目录/`PATH` 搜索）。实测：把 `probe_image2.exe` 单独拷到没有 DLL 的目录运行 → 进程直接起不来，Git Bash `EXIT=127`（对应 `STATUS_DLL_NOT_FOUND = 0xC0000135`，cmd 显示 `-1073741515`，桌面运行会弹 Windows 自己的“找不到 NAME.dll”对话框）。DLL 在但缺导出 → 进程起不来 `0xC0000139`（`STATUS_ENTRYPOINT_NOT_FOUND`）【文档，未实测】。安全提示（文档）：程序目录不要允许不可信用户写入，也不要依赖当前目录/PATH。
- `--image` 文件必须是 x86-64 的 PE32+ DLL（PE 导出表）；ELF、PE32、exe、无导出表都会被拒（`REFERENCE.md`）【文档】。
- `--image` DLL 里的 Rust 代码可以随意调用 Win32（它由 MSVC/Rust 正常链接、有 CRT），这是把 `SetWindowsHookExW`、`GetWindowDisplayAffinity`、`SendInput`、`EnumWindows`、`CreateWindowExW` 等“白名单外”API 带进 Rattle 程序的**推荐通道**——DLL 每次被调用要跨过 extern "C" 边界，函数签名只能用 C 类型（指针、整数、结构体 `#[repr(C)]`）。
- 实测 `probe_dll2.rs`（只导 `rattle_msgbox` + `rattle_add`）编译成 `dll2.dll` 也能链 `probe_image2.rt` 成功；`--image` 只接受**一个** DLL 这一事实未验证（一次只试了一个）。

### 4.4 回调：把 Rattle 函数交给 Windows 调用

【探针】`work/probe_createproteam.rt` 现场重跑：

```
CreateThread ok 8/8 codes [3, 5, 7, 9, 11, 13, 15, 17] callbacks=8
QPC freq=10000000 elapsed_ticks=9465
Sleep(50) took 50 ms by QPC; pid=57372
```

写法（摘要自 `work/probe_createproteam.rt`，略去了 worker 里的 QueryPerformanceCounter 细节，保留核心结构；完整原文见该文件）：

```rust
#![dialect(Rust)]
use std::sync::atomic::{AtomicU32, Ordering};

unsafe extern "win64" {
    fn CreateThread(attrs: *mut u8, stack: usize,
                    start: extern "win64" fn(*mut u8) -> u32,
                    param: *mut u8, flags: u32, tid: *mut u32) -> usize;
    fn WaitForSingleObject(h: usize, ms: u32) -> u32;
    fn GetExitCodeThread(h: usize, code: *mut u32) -> i32;
    fn CloseHandle(h: usize) -> i32;
}

static DONE: AtomicU32 = AtomicU32::new(0);

extern "win64" fn worker(param: *mut u8) -> u32 {
    let n = param as usize as u32;
    DONE.fetch_add(1, Ordering::SeqCst);
    n * 2 + 1
}

fn main() -> u8 {
    let mut code = 0u32;
    unsafe {
        let h = CreateThread(core::ptr::null_mut(), 0, worker, 7usize as *mut u8, 0, core::ptr::null_mut());
        WaitForSingleObject(h, 0xFFFF_FFFF);     // INFINITE
        GetExitCodeThread(h, &mut code);
        CloseHandle(h);
    }
    println!("code {}", code);
    0
}
```

- 回调函数用 `extern "win64"` 定义；它的地址交给 Windows 时，编译器会生成一个适配器，经 `_enter`（`docs-ref/repo/rattle_compiler_backend_windows_src_enter.rt`）设置好 Rattle 线程上下文（TLS 记录、栈上限、TlsAlloc/TlsGetValue/TlsSetValue），所以回调里可以用 `Vec`/heap/线程本地存储。程序若引用过任何“交给 Windows 的回调”，链接会额外导入 3 个 Tls 函数（`TLS_FUNCTIONS = ["TlsAlloc","TlsGetValue","TlsSetValue"]`，`enter.rt` 注释）——它们本身也在白名单里。
- 首线程（main）与 `thread::spawn` 创建的线程也都有线程记录；Windows `CreateThread` 造的线程第一次进入回调时从零建 TLS，回调结束（最外层返回）时销毁（`enter.rt` 注释）。
- 回调里 panic → 进程挂（消息 + `0xC000001D`），同普通线程。
- `docs-ref/repo/examples/callbacks_src_ctrl.rt` 有 `SetConsoleCtrlHandler` 样例（寄存器处理 Ctrl+Break）；`callbacks_src_thread.rt` 有线程里再回调 `EnumSystemLocalesEx`（second entry）的样例。这两份是官方仓库样例，**本次未在 bundle 里构建**（bundle 无对应 exe）【未验证】。

---

## 5. 已实测结论 / 不能做的事 / 未验证项

### 5.1 实测台账（2026-12-26，bundle 工具链）

| 探针/实验 | 命令 | 结果 |
|---|---|---|
| `hello.rt` | `bash b.sh hello && ./hello.exe` | `BUILD_EXIT=0`；`hello` |
| `probe_io.rt` | `./probe_io.exe`（copy 到临时目录） | fs/env/io OK；`Command err Unsupported`；`TcpListener bound 127.0.0.1:<port>` |
| `probe_threads.rt` | `./probe_threads.exe` | 100 spawn+join sum=5050；condvar pingpong 2000/2000；Builder `Ok(Ok(42))`；parallelism `Ok(32)` |
| `probe_createproteam.rt` | `./probe_createproteam.exe` | `CreateThread ok 8/8`，回调 8 次；QPC 频率 10000000；Sleep(50) 实测 50 ms |
| `probe_strings.rt` | `./probe_strings.exe` | UTF-8 println/eprintln 正常；`WriteConsoleW ok=0`（stdout 为管道）；format 正常 |
| `probe_pipe.rt` | `./probe_pipe.exe` | CreatePipe/WriteFile/ReadFile 中文往返 30 字节；关闭写端后 ReadFile 返回 0（err 109 = ERROR_BROKEN_PIPE）；`pipes OK` |
| `probe_procaddr.rt` | `./probe_procaddr.exe` | LoadLibraryExW(kernel32/user32) 非零；GetProcAddress GetTickCount 可调；MessageBoxTimeoutW 弹窗 3 秒后返回 1 |
| `probe_image.rt` + `probe_dll.dll` | `bash b.sh probe_image --image probe_dll.dll`；`./probe_image.exe` | `rattle_tick = 2991543913`、`rattle_add(40,2)=42` |
| `probe_image2.rt` + `probe_dll.dll` | `bash b.sh probe_image2 --image probe_dll.dll`；`./probe_image2.exe` | `rattle_msgbox returned 1` |
| `probe_dll.rs` 重编 | `~/.cargo/bin/rustc.exe --crate-type cdylib -O probe_dll.rs -o test_dll.dll` | 生成 119.5 KB DLL；链 `probe_image`/`probe_image2` 成功 |
| `probe_dll2.rs` 重编 | 同上 → `dll2.dll` | 只含 `rattle_msgbox`+`rattle_add`；链 `probe_image.rt` 报 `lacks rattle_tick`；链 `probe_image2.rt` 成功 |
| `refuse_gettick.rt` | `bash b.sh refuse_gettick` | `error: the program imports GetTickCount from Windows, which is not in the list...` |
| `refuse_msgbox.rt` / `refuse_createwin.rt` | 同上 | 分别报 `MessageBoxA` / `CreateWindowExW` 不在名单 |
| `refuse_externc.rt` | 同上 | `error: the program calls C code through GetTickCount, and a Windows program calls only extern "win64" functions, and functions that an --image has` |
| `probe_stdc_ok.rt` | `bash b.sh probe_stdc_ok` | 同上（`extern "C"` 的 `QueryPerformanceCounter` 被拒） |
| 无 `--target` | 去掉 `--target x86_64-windows` | `error: the program calls foreign code through ProcessPrng, so it needs an --image` |
| `-O3` | 用 `-O3` 替 `--baseline` | `error: can't read lib/core.rtb: No such file or directory` |
| `--incremental` / `--watch` | 追加参数 | 均报 `takes neither --incremental nor --watch yet, which patch an ELF file` |
| 缺 DLL 运行 | exe 与 DLL 分开 | `EXIT=127`（= 0xC0000135） |
| `rattle.exe` 缺 `rattle_host.dll` | 单独拷 `rattle.exe` 跑 `--print target-list` | `EXIT=127` |
| `langcheck.rt`（泛型/trait/集合/format/闭包/Result） | `bash b.sh langcheck`；运行 | 见 §2.8 输出 |
| `f_staticmut.rt` / `f_union.rt` | 同上 | 均 `BUILD_EXIT=0` 且输出 `1` |
| `f_macro.rt`（macro_rules、enum、match） | 同上 | `twice 42` / `area 8` |
| `f_packed.rt` | 同上 | `error: a field that is aligned to more than its struct's packed allows isn't supported yet` |
| `f_asm.rt` | 同上 | `error: no macro named asm is in scope` |
| `f_link.rt` / `f_link2.rt` | 同上 | 不带 unsafe 报 must be `unsafe`；带 `#[link]` 报 `...has no link` |
| `f_proc.rt` | 同上 | `std::process::id()` 可用；`Command` 返回 `Unsupported` |
| `f_panic.rt`（无头属性 vs 有头属性） | 同上 | 无头：越界读出 `347` 不 panic；有头：`panicked at f_panic.rt:5:20: index out of bounds...`，exit 132（0xC000001D） |
| `hw.rt`+`hw.windows.rt` 根文件 | `bash b.sh hw` | 运行 `from hw.rt (generic)` —— 根文件**不**替换 |
| `sub.rt`+`sub.windows.rt` 子模块 | `bash b.sh mroot` | 运行 `from sub.windows.rt` —— 子模块**被**替换 |
| `hr.rs` 作为根 | `app=hr.rs` | 构建运行 OK (`from hr.rs`) |

> 备注：临时实验都在 `~/.config/alma/scratch/rtcheck.MElr7Y/`（仓库外）里做，未改动 `rattle-probe/`。

### 5.2 能做什么 / 不能做什么（速查）

| 能做 | 方式 |
|---|---|
| 普通控制台程序、UTF-8 中文输入输出 | `println!`/`eprintln!`/`format!` |
| std 文件/目录/环境变量/时间/线程/同步/原子/集合 | 直接 `std::fs`、`std::env`、`std::time`、`std::thread`、`std::sync`、`std::collections` |
| TCP 监听/连接（Winsock 2.2，走 `std::net`） | `std::net::TcpListener::bind` 等（`std/src/os/windows/net.rt`） |
| 匿名管道 | kernel32 `CreatePipe` + `ReadFile`/`WriteFile` + `CloseHandle`（均白名单）；或 `std::io::pipe`（`std/src/io/pipe.rt` 存在，未实测 Windows） |
| 调用白名单里的 92 个 Win32/Winsock 函数 | `unsafe extern "win64"` 或 `std::os::windows::*` |
| 调用任意 Win32 API（user32/gdi32/shell32/advapi32…） | `LoadLibraryExW`+`GetProcAddress`+`transmute`（§4.2），或 `--image` DLL（§4.3） |
| 把 Rattle 函数作为回调交给 Windows | `extern "win64" fn` + `CreateThread`/`SetConsoleCtrlHandler`/`EnumSystemLocalesEx`（§4.4） |
| 安全随机数 | `std::os::windows::bcryptprimitives::ProcessPrng`（白名单）或 `std` 的 random（`streams.rt` 用它） |
| 控制台读写原始 UTF-16 | `GetStdHandle` + `WriteConsoleW`/`ReadConsoleW`（注意重定向时失败） |

| 不能做 / 受限 | 说明 |
|---|---|
| `std::process::Command` | `Unsupported`（实测）；没有 `spawn`/`CreateProcess` 的高层封装 |
| 直接 `extern "win64"` 调白名单外函数（含所有 user32） | 链接报错；必须 §4.2/§4.3 |
| 证明（verdict） | Windows 目标不支持任何证明步骤，必须 `--unproved`；没有 verdict |
| `-O3` 优化 | 需 `NAME.rtb` bodies 文件，bundle 的 std 没提供 → 报错 |
| `--incremental` / `--watch` / `-g` | Windows 拒绝 |
| `repr(packed)` 下对齐超限的字段 | 编译报错 |
| `asm!` / `core::arch` | 无此宏 |
| `#[link(...)]` | 报错 |
| panic 栈回溯 / 异常处理器遍历 | 没有 unwind 表；panic 直接 `0xC000001D` 终止 |
| Windows ARM64 | 未构建 |
| 非 ASCII 标识符、过程宏、build script、完整包管理器 | 缺失（`REFERENCE.md` §What is missing） |

### 5.3 未验证项（别当结论）

- `-O3`（含 `--whole-program`、`bodies --target x86_64-windows` 生成 `.rtb`）——没有 `.rtb`，只用过 `--baseline`。
- `#![targets("x86_64-windows")]` 的 crate 行为。
- 多 `--image`：一次只链过一个 DLL；多个是否可给、同名冲突等没试。
- 链到 DLL 后，把 `extern "C"` 指针传给 Windows 回调：文档说会被拒（“a pointer to an extern "C" function that Windows is to call” 被 link 拒绝）。
- 缺导出 DLL 的运行时行为（`0xC0000139`）——只验证了链接期报错，没运行。
- `std::net` 的完整收发（只测 `TcpListener::bind`）；`UdpSocket`、连接、DNS 解析。
- `std::io::pipe`、`std::sync::mpsc`（在 `lang/rust/sync/mpsc` 下存在）、`std::thread::scope`、`Barrier`、`OnceLock`/`LazyLock`。
- `#[thread_local]`、`#[derive(Drop)]` / 线性类型 / `#[total]` 等 plain-Rattle 特性（本手册全部用 dialect(Rust)）。
- `#[derive(Debug)]` 打印非 ASCII、`format!` 某些稀有格式符。
- `std::os::windows::fs::symlink_*`、`std::os::windows::io::AsRawSocket`。
- 多参数（>4）Win32 调用在 Rattle 侧自己声明的版本（`CreateFileW` 等由官方样例覆盖，本次未构建）；`probe_pipe.rt` 的 `CreatePipe` 只 4 参，`probe_procaddr.rt` 的 `MessageBoxTimeoutW` 6 参实测 OK（这是 §4.2 的动态调用）。
- 缺 `rattle.exe` 运行时用户代码 `--image` DLL 的具体搜索顺序细节（只按“放 exe 旁边”验证成功、不放就失败）。
- 控制台交互模式下的 `println!` 编码（只在 Git Bash 管道/终端下观察过；`std` 的 console 路径用 `WriteConsoleW` 是文档说法）。

### 5.4 写 Rattle/Windows 最容易踩的坑（清单）

1. **忘写 `#![dialect(Rust)]`**：无越界/溢出检查，坏数据静默传播（实测）。每个 `.rt` 第一行都要有。
2. **忘 `--target x86_64-windows`**：默认 Linux，并且报错信息是 `needs an --image`，不是“缺 target”，很误导。
3. **以为 Window API 都能直接调**：只有 92 个在名单（kernel32 67、ws2_32 22、iphlpapi 2、bcryptprimitives 1）；user32 全部要靠 `GetProcAddress` / `--image`。声明的函数没被调用不会触发检查（可放心留声明）。
4. **`extern "C"` 和 `extern "win64"` 混用**：调 Windows 用 `"win64"`；调 DLL 用 `"C"` 且必须 `--image`；给 Windows 的回调指针必须是 `extern "win64" fn`。
5. **DLL 不在 exe 旁边**：进程起不来（0xC0000135 / bash 127）；用 `--image` 时 DLL 名字条不带 `api-ms-`/系统 DLL 名。
6. **`-O3`**：别用，缺 `.rtb`；用 `--baseline`。`-g`/`--incremental`/`--watch` 也别用（被拒）。
7. **`.windows.rt` 放错位置**：只对子模块生效；crate 根文件不替换（实测）。
8. **`CreateThread` 的 `start` 参数类型**：`std` 的声明是 `usize`；自己声明成 `extern "win64" fn(*mut u8) -> u32` 直接传函数名（实测可行）。混用时注意类型匹配。
9. **panic 无展开**：析构不跑、资源不释放、进程直接掉；线程里 panic 同样致命。重要清理动作不要只靠 `Drop`。
10. **`assert!`/`panic!` 的消息**：只在 unconfined crate 打印（`REFERENCE.md`）；别依赖它的文案做诊断，自己 `eprintln!`。
11. **`WriteConsoleW` 重定向失败**：stdout 是管道/文件时返回 0（实测）；自己画控制台要处理 `GetFileType`/`WriteFile` 回退，或干脆用 `println!`。
12. **`GetLastError` 是线程局部的且会被后续调用覆盖**：失败后立刻读（`kernel32.rt` 注释：“Call it right after the failing call”）。
13. **UTF-16 零结尾**：所有 `*W` 路径/字符串 API 要自己 `wide()`（`encode_utf16().collect()` + `push(0)`）；`GetProcAddress` 名字却是零结尾单字节 `c"..."`。别弄反。
14. **`HANDLE`/`SOCKET` 都当 `usize`，但关闭方式不同**：文件/管道用 `CloseHandle`，socket 用 `closesocket`，不能混（`types.rt` / `ws2_32.rt` 注释）；`INVALID_HANDLE_VALUE = usize::MAX`，socket 的 `INVALID_SOCKET = usize::MAX`。
15. **`std::os::windows::*` 的函数大多要 `unsafe {}`**；只有 `safe fn` 免。别看到名字就直接调。
16. **`main` 退出码**：`fn main() -> u8 { 7 }` 就是进程退出码（官方样例 `src_exit_code.rt`）；`main` 返回后不等其它线程（`TerminateProcess`）。
17. **不要在 64 位里写 32 位整数当指针**：`HANDLE`/`Socket`/`usize` 都是 64 位（`types.rt`），`Bool` 是 `i32`（判 `!= 0`，不是 `== 1`）。
18. **`b.sh` 的输入名就是 `NAME.rt`**：`bash b.sh foo` 找不到 `foo.rt` 只报 `can't read foo.rt`；文件名大小写敏感于大小写不敏感的 NTFS 没问题，但相对路径是相对 `rattle-probe/work/`。

---

## 6. 附录：从 bundle 源码抄的签名

> 全部抄自 `rattle-probe/bundle/reference/lib/std/src/os/windows/`。完整签名以源码为准（另有每个函数的 Microsoft 文档路径和说明注释写在 `///` 里）。写 user 代码时可以直接 `use std::os::windows::kernel32::该函数` 而不是再抄一遍声明。

### 6.1 `kernel32.rt`（67 个，`unsafe extern "win64"` 内）

类型别名：`Handle = usize`，`Bool = i32`（`types.rt`）。`safe fn` 可免 `unsafe` 调用。

**进程 / 错误 / 环境 / 参数**
```rust
#[unconfined] pub safe fn ExitProcess(exit_code: u32) -> !;
pub safe fn GetCurrentProcess() -> Handle;
pub safe fn GetCurrentProcessId() -> u32;
pub safe fn GetLastError() -> u32;
pub safe fn SetLastError(code: u32);
pub fn GetModuleFileNameW(module: Handle, file_name: *mut u16, size: u32) -> u32;
pub fn GetCommandLineW() -> *const u16;
pub fn GetEnvironmentStringsW() -> *mut u16;
pub fn FreeEnvironmentStringsW(environment: *mut u16) -> Bool;
```

**等待 / 处理器**
```rust
pub safe fn Sleep(milliseconds: u32);
pub fn WaitForSingleObject(handle: Handle, milliseconds: u32) -> u32;   // WAIT_OBJECT_0=0, WAIT_TIMEOUT, WAIT_FAILED=0xFFFFFFFF
pub fn GetHandleInformation(object: Handle, flags: *mut u32) -> Bool;
pub fn SetHandleInformation(object: Handle, mask: u32, flags: u32) -> Bool;
pub fn CloseHandle(object: Handle) -> Bool;                              // 不能用于 socket / FindFirstFile 句柄
pub safe fn GetActiveProcessorCount(group: u16) -> u32;
pub fn GetProcessAffinityMask(process: Handle, process_mask: *mut usize, system_mask: *mut usize) -> Bool;
```

**字符串 / 时间**
```rust
pub fn CompareStringOrdinal(first: *const u16, first_length: i32, second: *const u16, second_length: i32, ignore_case: Bool) -> i32;
pub fn QueryPerformanceCounter(count: *mut i64) -> Bool;
pub fn QueryPerformanceFrequency(frequency: *mut i64) -> Bool;
pub fn GetSystemTimePreciseAsFileTime(time: *mut FileTime);
pub fn CreateWaitableTimerExW(attributes: *mut u8, name: *const u16, flags: u32, access: u32) -> Handle;
pub fn SetWaitableTimerEx(timer: Handle, due_time: *const i64, period: i32, completion_routine: usize, argument: *mut u8, wake_context: *mut u8, tolerable_delay: u32) -> Bool;
```

**标准流 / 控制台**
```rust
pub safe fn GetStdHandle(which: u32) -> Handle;      // STD_INPUT_HANDLE=0xFFFFFFF6, STD_OUTPUT_HANDLE=0xFFFFFFF5, STD_ERROR_HANDLE=0xFFFFFFF4
pub fn GetConsoleMode(console: Handle, mode: *mut u32) -> Bool;
pub fn WriteConsoleW(console: Handle, buffer: *const u16, count: u32, written: *mut u32, reserved: *mut u8) -> Bool;
pub fn ReadConsoleW(console: Handle, buffer: *mut u16, count: u32, read: *mut u32, control: *mut u8) -> Bool;
pub fn GetFileType(file: Handle) -> u32;             // FILE_TYPE_DISK=1, CHAR=2, PIPE=3, UNKNOWN=0
```

**文件**
```rust
pub fn CreateFileW(file_name: *const u16, desired_access: u32, share_mode: u32, security: *mut u8, creation_disposition: u32, flags_and_attributes: u32, template_file: Handle) -> Handle;
pub fn ReOpenFile(original: Handle, desired_access: u32, share_mode: u32, flags: u32) -> Handle;
pub fn ReadFile(file: Handle, buffer: *mut u8, count: u32, read: *mut u32, overlapped: *mut Overlapped) -> Bool;
pub fn WriteFile(file: Handle, buffer: *const u8, count: u32, written: *mut u32, overlapped: *mut Overlapped) -> Bool;
pub fn FlushFileBuffers(file: Handle) -> Bool;
pub fn SetFilePointerEx(file: Handle, distance: i64, new_position: *mut i64, method: u32) -> Bool;
pub fn GetFileSizeEx(file: Handle, size: *mut i64) -> Bool;
pub fn GetFileInformationByHandle(file: Handle, information: *mut ByHandleFileInformation) -> Bool;
pub fn GetFileInformationByHandleEx(file: Handle, class: u32, information: *mut u8, size: u32) -> Bool;
pub fn SetFileInformationByHandle(file: Handle, class: u32, information: *mut u8, size: u32) -> Bool;
pub fn GetFileAttributesW(file_name: *const u16) -> u32;
pub fn SetFileAttributesW(file_name: *const u16, attributes: u32) -> Bool;
pub fn SetFileTime(file: Handle, creation: *const FileTime, last_access: *const FileTime, last_write: *const FileTime) -> Bool;
pub fn LockFileEx(file: Handle, flags: u32, reserved: u32, length_low: u32, length_high: u32, overlapped: *mut Overlapped) -> Bool;
pub fn UnlockFileEx(file: Handle, reserved: u32, length_low: u32, length_high: u32, overlapped: *mut Overlapped) -> Bool;
```
（`CreateFileW` 注意：目录要 `FILE_FLAG_BACKUP_SEMANTICS`，失败返回 `INVALID_HANDLE_VALUE`=`usize::MAX`；`security` 传 null 则句柄不可继承；`ReadFile`/`WriteFile` 的 `count` 是 `u32`；管道写端关闭后 `ReadFile` 失败 `ERROR_BROKEN_PIPE` 或返回 0——探针实测关闭写端后 `ReadFile ok=0 got=0 err=109`。源码注释在 `kernel32.rt`。）

**目录 / 路径**
```rust
pub fn CreateDirectoryW(path_name: *const u16, security: *mut u8) -> Bool;
pub fn MoveFileExW(existing: *const u16, new_name: *const u16, flags: u32) -> Bool;
pub fn CreateHardLinkW(new_name: *const u16, existing: *const u16, security: *mut u8) -> Bool;   // NEW 名在前
pub fn CreateSymbolicLinkW(link: *const u16, target: *const u16, flags: u32) -> u8;               // LINK 在前，返回 BOOLEAN(1字节)
pub fn DeviceIoControl(device: Handle, control_code: u32, in_buffer: *mut u8, in_size: u32, out_buffer: *mut u8, out_size: u32, returned: *mut u32, overlapped: *mut Overlapped) -> Bool;
pub fn GetCurrentDirectoryW(size: u32, buffer: *mut u16) -> u32;
pub fn SetCurrentDirectoryW(path_name: *const u16) -> Bool;
pub fn GetFullPathNameW(file_name: *const u16, size: u32, buffer: *mut u16, file_part: *mut *mut u16) -> u32;
pub fn GetFinalPathNameByHandleW(file: Handle, buffer: *mut u16, size: u32, flags: u32) -> u32;
pub fn GetTempPathW(size: u32, buffer: *mut u16) -> u32;
pub fn GetSystemDirectoryW(buffer: *mut u16, size: u32) -> u32;
```

**管道 / 句柄复制**
```rust
pub fn CreatePipe(read_pipe: *mut Handle, write_pipe: *mut Handle, attributes: *mut u8, size: u32) -> Bool;
pub fn DuplicateHandle(source_process: Handle, source: Handle, target_process: Handle, target: *mut Handle, desired_access: u32, inherit: Bool, options: u32) -> Bool;
```
`CreatePipe` 的 `attributes` 传 null → 两端句柄都不可继承（文档）。探针实测：`CreatePipe(..., null_mut(), 4096)` 读写中文正常。

**线程 / 线程槽 / 回调**
```rust
pub fn CreateThread(attributes: *mut u8, stack_size: usize, start: usize, parameter: *mut u8, flags: u32, thread_id: *mut u32) -> Handle;
pub fn GetExitCodeThread(thread: Handle, exit_code: *mut u32) -> Bool;    // 仍在运行 = 259 (STILL_ACTIVE)
pub safe fn TlsAlloc() -> u32;
pub safe fn TlsGetValue(index: u32) -> *mut u8;
pub fn TlsSetValue(index: u32, value: *mut u8) -> Bool;
pub fn EnumSystemLocalesEx(procedure: usize, flags: u32, parameter: isize, reserved: *mut u8) -> Bool;
pub fn SetConsoleCtrlHandler(handler: extern "win64" fn(u32) -> i32, add: Bool) -> Bool;
pub fn GenerateConsoleCtrlEvent(control: u32, process_group: u32) -> Bool;
```
`CreateThread` 的 `start` 在 std 声明里是 `usize`；探针/官方样例自建块时声明为 `extern "win64" fn(*mut u8) -> u32`（见 §4.4）。

**复制 / 标准句柄 / 动态加载**
```rust
pub fn CopyFileExW(existing: *const u16, new_name: *const u16, progress: usize, data: *mut u8, cancel: *mut i32, flags: u32) -> Bool;
pub fn SetStdHandle(which: u32, handle: Handle) -> Bool;
pub fn LoadLibraryExW(name: *const u16, file: Handle, flags: u32) -> Handle;   // 系统 DLL 建议 flags=0x800 (LOAD_LIBRARY_SEARCH_SYSTEM32)
pub fn GetProcAddress(library: Handle, name: *const u8) -> usize;             // 零结尾 ASCII 名字；返回 0 表示无此导出
```

### 6.2 `ws2_32.rt`（22 个，`Socket = usize`，关闭用 `closesocket`，错误用 `WSAGetLastError`）

```rust
pub fn WSAStartup(version_requested: u16, data: *mut WsaData) -> i32;          // 先调一次；版本 2.2 = 0x0202
pub fn WSACleanup() -> i32;
pub safe fn WSAGetLastError() -> i32;
pub fn WSADuplicateSocketW(socket: Socket, process: u32, info: *mut u8) -> i32;
pub fn WSASocketW(af: i32, kind: i32, protocol: i32, info: *mut u8, group: u32, flags: u32) -> Socket;
pub fn closesocket(socket: Socket) -> i32;
pub fn bind(socket: Socket, name: *const u8, name_length: i32) -> i32;
pub fn listen(socket: Socket, backlog: i32) -> i32;
pub fn accept(socket: Socket, name: *mut u8, name_length: *mut i32) -> Socket;
pub fn connect(socket: Socket, name: *const u8, name_length: i32) -> i32;
pub fn shutdown(socket: Socket, how: i32) -> i32;
pub fn send(socket: Socket, buffer: *const u8, length: i32, flags: i32) -> i32;
pub fn recv(socket: Socket, buffer: *mut u8, length: i32, flags: i32) -> i32;
pub fn sendto(socket: Socket, buffer: *const u8, length: i32, flags: i32, to: *const u8, to_length: i32) -> i32;
pub fn recvfrom(socket: Socket, buffer: *mut u8, length: i32, flags: i32, from: *mut u8, from_length: *mut i32) -> i32;
pub fn getsockname(socket: Socket, name: *mut u8, name_length: *mut i32) -> i32;
pub fn getpeername(socket: Socket, name: *mut u8, name_length: *mut i32) -> i32;
pub fn setsockopt(socket: Socket, level: i32, name: i32, value: *const u8, length: i32) -> i32;
pub fn getsockopt(socket: Socket, level: i32, name: i32, value: *mut u8, length: *mut i32) -> i32;
pub fn ioctlsocket(socket: Socket, command: i32, argument: *mut u32) -> i32;
pub fn WSAIoctl(socket: Socket, control_code: u32, in_buffer: *mut u8, in_size: u32, out_buffer: *mut u8, out_size: u32, returned: *mut u32, overlapped: *mut Overlapped, routine: usize) -> i32;
pub fn WSAPoll(entries: *mut PollFd, count: u32, timeout: i32) -> i32;
```
`ws2_32.rt` 注释要点：`WSASocketW`/`accept` 失败给 `INVALID_SOCKET`（全 1）而其它函数返回 0 或计数（失败 -1 `SOCKET_ERROR`），错误码 ≥10000 用 `WSAGetLastError`；`std` 把 socket 表示成「低位置 1 的描述符」(`descriptor.rt`)，所以 `std::os::windows::io::AsRawSocket` 才拿得到真正的 `SOCKET`。

### 6.3 其它两个 DLL

```rust
// bcryptprimitives.rt
pub fn ProcessPrng(data: *mut u8, size: usize) -> Bool;      // 永不失败
// iphlpapi.rt
pub fn GetNetworkParams(info: *mut FixedInfo, size: *mut u32) -> u32;
pub fn GetAdaptersAddresses(family: u32, flags: u32, reserved: *mut u8, adapters: *mut u8, size: *mut u32) -> u32;
```

### 6.4 常用常量（`consts.rt`）与类型（`types.rt`）

```rust
// consts.rt 摘录（全表 172 个）
pub const INFINITE: u32 = 0xFFFFFFFF;
pub const INVALID_HANDLE_VALUE: usize = 0xFFFFFFFFFFFFFFFF;
pub const STD_INPUT_HANDLE: u32 = 0xFFFFFFF6;
pub const STD_OUTPUT_HANDLE: u32 = 0xFFFFFFF5;
pub const STD_ERROR_HANDLE: u32 = 0xFFFFFFF4;
pub const WAIT_OBJECT_0: u32 = 0;
pub const GENERIC_READ: u32 = 0x80000000;
pub const GENERIC_WRITE: u32 = 0x40000000;
pub const CREATE_NEW: u32 = 1;
pub const CREATE_ALWAYS: u32 = 2;
pub const OPEN_EXISTING: u32 = 3;
pub const OPEN_ALWAYS: u32 = 4;
pub const TRUNCATE_EXISTING: u32 = 5;
pub const FILE_SHARE_READ: u32 = 1;
pub const FILE_SHARE_WRITE: u32 = 2;
pub const FILE_SHARE_DELETE: u32 = 4;
pub const FILE_ATTRIBUTE_READONLY: u32 = 1;
pub const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;
pub const FILE_ATTRIBUTE_NORMAL: u32 = 0x80;
pub const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
pub const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x2000000;
pub const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x200000;
pub const FILE_BEGIN: u32 = 0;
pub const FILE_CURRENT: u32 = 1;
pub const FILE_END: u32 = 2;
pub const FILE_TYPE_UNKNOWN: u32 = 0;
pub const FILE_TYPE_DISK: u32 = 1;
pub const FILE_TYPE_CHAR: u32 = 2;
pub const FILE_TYPE_PIPE: u32 = 3;
pub const MOVEFILE_REPLACE_EXISTING: u32 = 1;
pub const ERROR_SUCCESS: u32 = 0;
pub const ERROR_FILE_NOT_FOUND: u32 = 2;
pub const ERROR_ACCESS_DENIED: u32 = 5;
```
注意：`consts.rt` 里**没有** `LOAD_LIBRARY_SEARCH_SYSTEM32` 常量——只有 `kernel32.rt` 的 `LoadLibraryExW` 注释里提到它（值 `0x800`）。用之前自己 `const` 一个或写字面量 `0x800`（本手册作者 grep 过 `consts.rt`，确认没有该符号）。

```rust
// types.rt 摘录
pub type Handle = usize;
pub type Bool = i32;
pub type Socket = usize;
#[repr(C)] #[derive(Clone, Copy)] pub struct FileTime { pub low: u32, pub high: u32 }
#[repr(C)] #[derive(Clone, Copy)] pub struct Overlapped { pub internal: usize, pub internal_high: usize, pub offset: u32, pub offset_high: u32, pub event: Handle }
#[repr(C)] #[derive(Clone, Copy)] pub struct ByHandleFileInformation { pub attributes: u32, pub creation_time: FileTime, pub last_access_time: FileTime, pub last_write_time: FileTime, pub volume_serial_number: u32, pub file_size_high: u32, pub file_size_low: u32, pub number_of_links: u32, pub file_index_high: u32, pub file_index_low: u32 }
#[repr(C)] #[derive(Clone, Copy)] pub struct WsaData { pub version: u16, pub high_version: u16, pub max_sockets: u16, pub max_udp_datagram: u16, pub vendor_info: *mut u8, pub description: [u8; 257], pub system_status: [u8; 129] }
#[repr(C)] #[derive(Clone, Copy)] pub struct PollFd { pub socket: Socket, pub events: i16, pub revents: i16 }
#[repr(C)] #[derive(Clone, Copy)] pub struct Linger { pub on: u16, pub seconds: u16 }
```
（`types.rt` 全文 295 行，含 `SockAddrIn`/`SockAddrIn6`/`FixedInfo`/`IpAdapterAddresses`/`SecurityAttributes`/`FileBasicInfo` 等，写 FFI 结构体时直接从那里抄。）

### 6.5 白名单 92 个函数全表

> 生成源：`rattle_compiler_backend_abi_ffi_foreign_src_windows_known_imports.rt`（`pub const KNOWN_IMPORTS: [(&str, &str); 92]`），由 `windows_imports.py` 从 `std/src/os/windows/` 自动抽取。想在白名单里加函数＝改上游 std 源码并重新生成，bundle 里改不了。

- **kernel32.dll（67）**：ExitProcess, GetCurrentProcess, GetCurrentProcessId, GetLastError, SetLastError, GetModuleFileNameW, GetCommandLineW, GetEnvironmentStringsW, FreeEnvironmentStringsW, Sleep, WaitForSingleObject, GetHandleInformation, SetHandleInformation, CloseHandle, GetActiveProcessorCount, GetProcessAffinityMask, CompareStringOrdinal, QueryPerformanceCounter, QueryPerformanceFrequency, GetSystemTimePreciseAsFileTime, CreateWaitableTimerExW, SetWaitableTimerEx, GetStdHandle, GetConsoleMode, WriteConsoleW, ReadConsoleW, GetFileType, CreateFileW, ReOpenFile, ReadFile, WriteFile, FlushFileBuffers, SetFilePointerEx, GetFileSizeEx, GetFileInformationByHandle, GetFileInformationByHandleEx, SetFileInformationByHandle, GetFileAttributesW, SetFileAttributesW, SetFileTime, LockFileEx, UnlockFileEx, CreateDirectoryW, MoveFileExW, CreateHardLinkW, CreateSymbolicLinkW, DeviceIoControl, GetCurrentDirectoryW, SetCurrentDirectoryW, GetFullPathNameW, GetFinalPathNameByHandleW, GetTempPathW, GetSystemDirectoryW, CreatePipe, DuplicateHandle, CreateThread, GetExitCodeThread, TlsAlloc, TlsGetValue, TlsSetValue, EnumSystemLocalesEx, SetConsoleCtrlHandler, GenerateConsoleCtrlEvent, CopyFileExW, SetStdHandle, LoadLibraryExW, GetProcAddress
- **ws2_32.dll（22）**：WSAStartup, WSACleanup, WSAGetLastError, WSADuplicateSocketW, WSASocketW, closesocket, bind, listen, accept, connect, shutdown, send, recv, sendto, recvfrom, getsockname, getpeername, setsockopt, getsockopt, ioctlsocket, WSAIoctl, WSAPoll
- **iphlpapi.dll（2）**：GetNetworkParams, GetAdaptersAddresses
- **bcryptprimitives.dll（1）**：ProcessPrng

（共 92 个唯一函数名；不在此表的一切 Win32 函数都不能出现在被调用的 `extern "win64"` 里；运行期 `GetProcAddress` 拿到的除外。）

### 6.6 源码 / 文档索引

| 主题 | 路径 |
|---|---|
| 构建脚本 | `rattle-probe/work/b.sh` |
| Windows 构建与缺失项文档 | `rattle-probe/docs-ref/rattle_docs_windows.md`（§Build and run a first program / §What is missing） |
| 语言参考（A crate、Starting with no proofs、The language、A panic aborts、What is missing） | `rattle-probe/docs-ref/REFERENCE.md` |
| `--image`、链接、搜索路径、DLL 导出检查 | `rattle-probe/docs-ref/REFERENCE.md` §A crate |
| 白名单生成器 | `rattle-probe/docs-ref/repo/rattle_compiler_backend_windows_check_windows_imports.py` |
| 白名单表 | `rattle-probe/docs-ref/repo/rattle_compiler_backend_abi_ffi_foreign_src_windows_known_imports.rt` |
| 回调 `_enter` 机制 | `rattle-probe/docs-ref/repo/rattle_compiler_backend_windows_src_enter.rt` |
| 官方 Windows 样例（回调/参数/线程） | `rattle-probe/docs-ref/repo/examples/`（`src_threads.rt` `src_main_threads.rt` `src_pingpong.rt` `callbacks_src_*.rt` `imports_src_*.rt` `src_hello.rt` `src_exit_code.rt`） |
| 官方语言样例程序 | `rattle-probe/bundle/reference/progs/*/main.rt`（`bank` `rpn` `word_frequency` `fraction_arithmetic` `game_of_life` `grades` `life` `sequences`） |
| std Windows 接口 | `rattle-probe/bundle/reference/lib/std/src/os/windows/`（`kernel32.rt` `ws2_32.rt` `iphlpapi.rt` `bcryptprimitives.rt` `types.rt` `consts.rt` `wide.rt` `ffi.rt` `fs.rt` `io.rt` …） |
| std 模块导出 | `rattle-probe/bundle/reference/lib/std/src/os/windows.rt`、`lib.rt`、`prelude.rt`、`macros.rt` |
| Windows 线程/nanosleep 实现说明 | `rattle-probe/bundle/reference/lib/std/src/os/windows/threads.rt` |
| Windows 网络实现说明 | `rattle-probe/bundle/reference/lib/std/src/os/windows/net.rt` |
| 已有探针 | `rattle-probe/work/probe_*.rt`（9 个）+ `hello.rt` + `refuse_*.rt`（4 个）+ `probe_dll.rs`/`probe_dll2.rs` |
