# 宏与物理符号

$$
\newcommand{\aop}[1]{\hat{\mathbf{#1}}}
$$

前面定义的算符 $\aop{A}$ 在下式中再次使用。

$$
\bra{\phi}\aop{A}\ket{\psi} = \dv{f}{x}
\label{matrix}
$$

引用矩阵元 $\eqref{matrix}$，再写一个带可选参数的宏。

$$
\newcommand{\field}[2][x]{\mathcal{#2}(#1)}
\field{F} + \field[y]{G}
$$

