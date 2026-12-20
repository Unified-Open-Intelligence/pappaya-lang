# Classic algorithms

This chapter puts the earlier chapters to work on five classic problems.

## Linear search

Look at each item in turn until the one you want turns up.

```papx
function position_of(items: List[String], wanted: String) -> Option[Int] {
    var position = 0;
    while position < len(items) {
        if items[position] == wanted {
            return Some(position);
        }
        position = position + 1;
    }
    return None;
}

function main() -> List[Option[Int]] {
    let menu = ["soup", "bread", "salad", "cake"];
    return [position_of(menu, "salad"), position_of(menu, "pie")];
}
```

It prints:

```stdout
[Some(2), None]
```

It exits with status:

```status
0
```

`return` ends the loop and the function as soon as the item is found. If the loop ends without finding it, the answer is `None`.

## Binary search

In a sorted list, look at the middle item. If it is too small, the item you want can only be in the upper half; if it is too big, only in the lower half. Each step halves what is left, so in a list of a million items it looks at no more than twenty middle items.

```papx
function binary_search(sorted: List[Int], wanted: Int) -> Option[Int] {
    var low = 0;
    var high = len(sorted) - 1;
    while low <= high {
        let middle = low + (high - low) / 2;
        if sorted[middle] == wanted {
            return Some(middle);
        } else if sorted[middle] < wanted {
            low = middle + 1;
        } else {
            high = middle - 1;
        }
    }
    return None;
}

function main() -> List[Option[Int]] {
    let primes = [2, 3, 5, 7, 11, 13, 17, 19, 23, 29];
    return [binary_search(primes, 17), binary_search(primes, 4)];
}
```

It prints:

```stdout
[Some(6), None]
```

It exits with status:

```status
0
```

`low + (high - low) / 2` finds the middle without adding `low` and `high` together, so it cannot overflow even for very long lists.

## Sorting

Insertion sort takes each item in turn and moves it left until the item before it is no bigger. It is slow for long lists, but short and clear.

```papx
function sort_in_place(inout items: List[Int]) {
    var next = 1;
    while next < len(items) {
        let current = items[next];
        var place = next;
        while place > 0 and items[place - 1] > current {
            items[place] = items[place - 1];
            place = place - 1;
        }
        items[place] = current;
        next = next + 1;
    }
}

function sorted(numbers: List[Int]) -> List[Int] {
    var items = numbers;
    sort_in_place(inout items);
    return items;
}

function main() -> List[List[Int]] {
    var scores = [42, 7, 19, 7, 3];
    let copy = sorted(scores);
    let before = scores;
    sort_in_place(inout scores);
    return [copy, before, scores];
}
```

It prints:

```stdout
[[3, 7, 7, 19, 42], [42, 7, 19, 7, 3], [3, 7, 7, 19, 42]]
```

It exits with status:

```status
0
```

`sort_in_place` takes its list as an `inout` parameter, so it changes the caller's list: after `sort_in_place(inout scores)`, `scores` itself is sorted. `sorted` copies the list into `items`, sorts the copy and gives it back, so calling `sorted(scores)` leaves `scores` as it was.

## Recursion

A function may call itself. Each call works on a smaller problem, until the problem is small enough to answer at once.

The factorial of `n` is `1 × 2 × … × n`, and the factorial of 0 is 1. A negative number has no factorial, and the factorial of any number above 20 is too big for an `Int`, so this `factorial` gives back an `Option`: `None` for both. It answers `None` for a number above 20 at once, before it calls itself, because a chain of calls has a limit (shown below) that `factorial(20000)` would pass.

```papx
function factorial(n: Int) -> Option[Int] {
    if n < 0 or n > 20 {
        return None;
    }
    if n <= 1 {
        return Some(1);
    }
    match factorial(n - 1) {
        Some(smaller) => { return checked_mul(n, smaller); }
        None => { return None; }
    }
}

function main() -> List[Option[Int]] {
    return [factorial(0), factorial(5), factorial(20), factorial(21), factorial(20000), factorial(-1)];
}
```

It prints:

```stdout
[Some(1), Some(120), Some(2432902008176640000), None, None, None]
```

It exits with status:

```status
0
```

`checked_mul` multiplies, or gives back `None` when the answer would not fit. Here it never has to, because the check before it keeps every answer at or below the factorial of 20, but it keeps the function safe if that check is ever changed.

A chain of calls may be at most 10,000 deep. A function that never stops calling itself is stopped there.

```papx
function depth(n: Int) -> Int {
    return depth(n + 1);
}

function main() -> Int {
    return depth(1);
}
```

It writes to standard error:

```stderr
example.papx:2:12: R0004 (R17) calls are nested more than 10000 deep
  |
2 |     return depth(n + 1);
  |            ^^^^^^^^^^^^

```

It exits with status:

```status
2
```

## Dynamic programming

Some problems are built from smaller copies of themselves that overlap. Dynamic programming works out each smaller answer once and keeps it in a list. Each new answer is built from the answers kept.

The problem: what is the fewest coins that make an amount? With coins of 1, 3 and 4, the amount 6 needs two coins, 3 and 3. Always taking the biggest coin first gives 4, 1 and 1, which is three.

```papx
function fewest_coins(coins: List[Int], amount: Int) -> Result[Option[Int], String] {
    if amount < 0 or amount > 1000 {
        return Err("the amount must be from 0 to 1000");
    }
    let impossible = amount + 1;
    var best = [0];
    var value = 1;
    while value <= amount {
        var fewest = impossible;
        for coin in coins {
            if coin > 0 and coin <= value and best[value - coin] + 1 < fewest {
                fewest = best[value - coin] + 1;
            }
        }
        push(inout best, fewest);
        value = value + 1;
    }
    if best[amount] == impossible {
        return Ok(None);
    }
    return Ok(Some(best[amount]));
}

function main() -> List[Result[Option[Int], String]] {
    return [
        fewest_coins([1, 3, 4], 6),
        fewest_coins([5, 10], 3),
        fewest_coins([0, -2, 2], 4),
        fewest_coins([1], 1000),
        fewest_coins([1], 1001),
        fewest_coins([1], -1),
        fewest_coins([1], 9223372036854775807),
    ];
}
```

It prints:

```stdout
[Ok(Some(2)), Ok(None), Ok(Some(2)), Ok(Some(1000)), Err("the amount must be from 0 to 1000"), Err("the amount must be from 0 to 1000"), Err("the amount must be from 0 to 1000")]
```

It exits with status:

```status
0
```

`best[value]` is the fewest coins for each amount from 0 up. To make `value`, try each coin as the last one: the rest is `value - coin`, an amount already worked out. No amount uses more than `amount` coins, so `impossible` marks an amount that no coins can make, and `Ok(None)` says so.

The list holds one entry for every amount up to the one asked for, so the function accepts amounts from 0 to 1000, the largest amount the run accepts, and gives back an `Err` for any other. Inside that range no sum can overflow. A coin worth 0 or less is skipped, so no position outside the list is ever read.

## In English

```papx
function count_down(out_0: Stdout, n: Int) {
    print(out_0, to_string(n));
    if n > 0 { count_down(out_0, n - 1); }
}
function main(out_0: Stdout) {
    count_down(out_0, 2);
}
```

It prints:

```stdout
2
1
0
```

It exits with status:

```status
0
```

Draft English, from the spec case `e9-procedure-calls-itself`:

```pap e9-procedure-calls-itself
To count down using n (number):
1. Say the n.
2. If the n is more than 0 (0 is not included), count down using (the n minus 1).
Count down using 2.
```
