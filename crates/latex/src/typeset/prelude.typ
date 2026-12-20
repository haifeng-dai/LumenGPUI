#set page(
  width: auto,
  height: auto,
  margin: 1pt,
  fill: none,
)

#set text(
  size: 16pt,
  fill: black,
  top-edge: "bounds",
  bottom-edge: "bounds",
)

#set par(leading: 0pt)

#let mitexsqrt(..args) = {
  let p = args.pos()
  if p.len() == 1 {
    math.sqrt(p.first())
  } else {
    let degree = p.first().children.slice(1, -1).sum()
    math.root(degree, p.last())
  }
}

#let pmod(n) = $quad (mod thick n)$
#let stackrel(label, base) = math.attach(math.limits(base), t: label)
#let aligned(body) = math.display(body)
#let mitexmathbf(it) = math.bold(math.upright(it))
#let textmath(it) = it
#let textrm(it) = math.upright(it)
#let pmatrix = math.mat.with(delim: "(")
#let bmatrix = math.mat.with(delim: "[")
