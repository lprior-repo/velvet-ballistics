// Offline conformance only. No code or imports read from agent programs.
package main

import (
	"cel.dev/cel-go/cel"
	"fmt"
	"github.com/philandstuff/dhall-golang/v6"
	"log"
)

func main() {
	env, err := cel.NewEnv(cel.Variable("x", cel.IntType))
	if err != nil {
		log.Fatal(err)
	}
	for _, op := range []string{"==", "!=", "<", "<=", ">", ">="} {
		for k := 0; k <= 64; k++ {
			expr := fmt.Sprintf("x%s%d", op, k)
			ast, issues := env.Compile(expr)
			if issues.Err() != nil {
				log.Fatal(issues.Err())
			}
			program, e := env.Program(ast)
			if e != nil {
				log.Fatal(e)
			}
			var lo, hi uint64
			for x := 0; x <= 64; x++ {
				v, _, e := program.Eval(map[string]any{"x": int64(x)})
				if e != nil {
					log.Fatal(e)
				}
				if v.Value().(bool) {
					if x == 64 {
						hi = 1
					} else {
						lo |= 1 << x
					}
				}
			}
			fmt.Printf("%s %x%016x\n", expr, hi, lo)
		}
	}
	for _, expr := range []string{
		"List/fold Bool [ True, True, False ] Natural (λ(x : Bool) → λ(a : Natural) → if x then a + 1 else a) 0",
		"List/fold Bool [ True, True, False ] Bool (λ(x : Bool) → λ(a : Bool) → x && a) True",
		"List/fold Bool [ True, True, False ] Bool (λ(x : Bool) → λ(a : Bool) → x || a) False"} {
		var out any
		if err := dhall.Unmarshal([]byte(expr), &out); err != nil {
			log.Fatal(err)
		}
		fmt.Printf("fold %v\n", out)
	}
}
