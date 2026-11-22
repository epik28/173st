//! Atomic probe for the frozen CRAFTS-001 native crafting registry.
//!
//! Reads the exact C01 TSV (`tests/fixtures/crafting_registry/native.tsv`, or a
//! byte-identical `input.tsv`) from stdin, derives one positive grid and the
//! relevant near-misses for each recipe, and prints self-describing rows:
//!
//! ```text
//! #CRAFTING_REGISTRY_PROBE\t1\t<native.tsv sha256>\t<case count>
//! #case\tvariant\twidth\theight\tcells\tresult_id\tresult_count\tresult_damage
//! <index>\t<variant>\t<w>\t<h>\t<id:count:damage,...|->\t<id|->\t<count|->\t<damage|->
//! ```
//!
//! Every output row carries the exact grid that was evaluated, so a Java
//! reference can replay the same `InventoryCrafting` states. Invalid input is
//! rejected before any byte reaches stdout.

use std::{
    collections::BTreeSet,
    io::{self, Read, Write},
};

use beta_core::{
    basic_crafting::Stack,
    crafting::{NATIVE_TSV_SHA256, RECIPE_COUNT, result_in},
};

const MAX_INPUT_BYTES: usize = 1_000_000;
const JAR_SHA: &str = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c";
const HEADER: &str = "#CRAFTING_REGISTRY_NATIVE";
const CASE_HEADER: &str =
    "#case index kind width height ingredients result_id result_count result_damage";
const CLASS_NAMES: [&str; 10] = ["hk", "is", "tt", "dt", "ky", "mq", "iz", "aa", "wl", "uu"];
const PROBE_HEADER: &str = "#CRAFTING_REGISTRY_PROBE";
const ROW_HEADER: &str =
    "#case\tvariant\twidth\theight\tcells\tresult_id\tresult_count\tresult_damage";
const EXPECTED_SHAPED: usize = 120;
const EXPECTED_SHAPELESS: usize = 31;
const EXPECTED_IDS: usize = 143;
const EXPECTED_INGREDIENTS: usize = 642;
const EXPECTED_WILDCARDS: usize = 204;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Ingredient {
    id: u16,
    count: u8,
    damage: i16,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct NativeRecipe {
    index: u16,
    shapeless: bool,
    width: usize,
    height: usize,
    ingredients: Vec<Option<Ingredient>>,
    result: (u16, u8, u16),
}

struct Case {
    index: u16,
    variant: &'static str,
    width: usize,
    height: usize,
    cells: Vec<Option<Stack>>,
}

fn decimal(field: &str, label: &str) -> Result<u32, String> {
    if field.is_empty()
        || !field.bytes().all(|byte| byte.is_ascii_digit())
        || (field.len() > 1 && field.starts_with('0'))
    {
        return Err(format!("{label}: non-canonical decimal {field:?}"));
    }
    field
        .parse::<u32>()
        .map_err(|_| format!("{label}: decimal out of range {field:?}"))
}

fn signed(field: &str, label: &str) -> Result<i16, String> {
    let (negative, digits) = match field.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, field),
    };
    let value = decimal(digits, label)?;
    if value > i16::MAX as u32 {
        return Err(format!("{label}: integer out of range {field:?}"));
    }
    Ok(if negative {
        -(value as i16)
    } else {
        value as i16
    })
}

fn parse_stack(field: &str, label: &str) -> Result<Ingredient, String> {
    let parts: Vec<_> = field.split(':').collect();
    if parts.len() != 3 {
        return Err(format!("{label}: expected id:count:damage"));
    }
    let id = decimal(parts[0], &format!("{label} id"))?;
    let count = decimal(parts[1], &format!("{label} count"))?;
    let damage = signed(parts[2], &format!("{label} damage"))?;
    if !(1..=u32::from(u16::MAX)).contains(&id) || count == 0 || count > u32::from(u8::MAX) {
        return Err(format!("{label}: native stack fields out of domain"));
    }
    if damage < -1 {
        return Err(format!("{label}: damage cannot be below the -1 wildcard"));
    }
    Ok(Ingredient {
        id: id as u16,
        count: count as u8,
        damage,
    })
}

fn class_hash(line: &str, name: &str) -> Result<(), String> {
    let mut fields = line.split(' ');
    if fields.next() != Some("#class_sha256")
        || fields.next() != Some(name)
        || fields.next().is_none_or(|hash| {
            hash.len() != 64
                || !hash
                    .bytes()
                    .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        })
        || fields.next().is_some()
    {
        return Err(format!("malformed or reordered class hash row for {name}"));
    }
    Ok(())
}

fn parse_native(input: &[u8]) -> Result<Vec<NativeRecipe>, String> {
    if input.is_empty() || input.len() > MAX_INPUT_BYTES {
        return Err("input is empty or exceeds byte limit".to_owned());
    }
    let text = std::str::from_utf8(input).map_err(|_| "input must be ASCII".to_owned())?;
    if !text.is_ascii() || !text.ends_with('\n') || text.contains('\r') {
        return Err("input must be ASCII with canonical LF endings".to_owned());
    }
    let lines: Vec<_> = text[..text.len() - 1].split('\n').collect();
    if lines.len() != 12 + RECIPE_COUNT {
        return Err(format!(
            "expected {} lines, got {}",
            12 + RECIPE_COUNT,
            lines.len()
        ));
    }
    if lines[0] != format!("{HEADER} 1 {JAR_SHA}") {
        return Err("native registry header or pinned JAR hash mismatch".to_owned());
    }
    for (offset, name) in CLASS_NAMES.iter().enumerate() {
        class_hash(lines[offset + 1], name)?;
    }
    if lines[11] != CASE_HEADER {
        return Err("native case header mismatch".to_owned());
    }

    let mut recipes = Vec::with_capacity(RECIPE_COUNT);
    let mut distinct = BTreeSet::new();
    let mut ingredients = 0;
    let mut wildcards = 0;
    let mut shaped = 0;
    let mut shapeless = 0;
    for (position, line) in lines[12..].iter().enumerate() {
        let label = format!("recipe row {position}");
        let fields: Vec<_> = line.split('\t').collect();
        if fields.len() != 8 {
            return Err(format!("{label}: expected eight tab-separated fields"));
        }
        let index = decimal(fields[0], &format!("{label} index"))? as usize;
        if index != position {
            return Err(format!("{label}: index must increase from zero"));
        }
        let shapeless_recipe = match fields[1] {
            "is" => false,
            "tt" => true,
            other => return Err(format!("{label}: unknown kind {other:?}")),
        };
        let width = decimal(fields[2], &format!("{label} width"))? as usize;
        let height = decimal(fields[3], &format!("{label} height"))? as usize;
        if shapeless_recipe {
            if width != 0 || height != 0 {
                return Err(format!("{label}: shapeless dimensions must be zero"));
            }
            shapeless += 1;
        } else {
            if !(1..=3).contains(&width) || !(1..=3).contains(&height) {
                return Err(format!("{label}: shaped dimensions outside 1..=3"));
            }
            shaped += 1;
        }
        if fields[4].is_empty() {
            return Err(format!("{label}: empty ingredient list"));
        }
        let cells: Vec<_> = fields[4].split(',').collect();
        if cells.iter().any(|cell| cell.is_empty()) {
            return Err(format!("{label}: empty ingredient cell"));
        }
        let mut parsed = Vec::with_capacity(cells.len());
        for (cell_index, cell) in cells.iter().enumerate() {
            if *cell == "-" {
                if shapeless_recipe {
                    return Err(format!("{label}: shapeless ingredients cannot be empty"));
                }
                parsed.push(None);
                continue;
            }
            let stack = parse_stack(cell, &format!("{label} cell {cell_index}"))?;
            if stack.damage > 15 {
                return Err(format!(
                    "{label} cell {cell_index}: damage outside native range"
                ));
            }
            distinct.insert(stack.id);
            ingredients += 1;
            if stack.damage == -1 {
                wildcards += 1;
            }
            parsed.push(Some(stack));
        }
        if !shapeless_recipe && parsed.len() != width * height {
            return Err(format!(
                "{label}: shaped cell count must equal width × height"
            ));
        }
        if shapeless_recipe && parsed.is_empty() {
            return Err(format!("{label}: shapeless recipe needs an ingredient"));
        }
        let result_id = decimal(fields[5], &format!("{label} result id"))?;
        let result_count = decimal(fields[6], &format!("{label} result count"))?;
        let result_damage = decimal(fields[7], &format!("{label} result damage"))?;
        if !(1..=u32::from(u16::MAX)).contains(&result_id)
            || result_count == 0
            || result_count > u32::from(u8::MAX)
            || result_damage > 15
        {
            return Err(format!("{label}: result fields out of native domain"));
        }
        let result_id = result_id as u16;
        distinct.insert(result_id);
        recipes.push(NativeRecipe {
            index: index as u16,
            shapeless: shapeless_recipe,
            width,
            height,
            ingredients: parsed,
            result: (result_id, result_count as u8, result_damage as u16),
        });
    }
    if (shaped, shapeless, distinct.len(), ingredients, wildcards)
        != (
            EXPECTED_SHAPED,
            EXPECTED_SHAPELESS,
            EXPECTED_IDS,
            EXPECTED_INGREDIENTS,
            EXPECTED_WILDCARDS,
        )
    {
        return Err(format!(
            "native registry summary mismatch: shaped={shaped} shapeless={shapeless} \
             ids={} ingredients={ingredients} wildcards={wildcards}",
            distinct.len()
        ));
    }
    Ok(recipes)
}

fn materialize(
    recipe: &NativeRecipe,
    counts: Counts,
    wildcard: Wildcard,
) -> (usize, usize, Vec<Option<Stack>>) {
    let needs_table = (!recipe.shapeless && (recipe.width > 2 || recipe.height > 2))
        || (recipe.shapeless && recipe.ingredients.len() > 4);
    let (width, height) = if needs_table { (3, 3) } else { (2, 2) };
    let mut cells = vec![None; width * height];
    let fill = |ingredient: Ingredient, slot: usize, cells: &mut Vec<Option<Stack>>| {
        let damage = if ingredient.damage == -1 {
            match wildcard {
                Wildcard::Zero => 0,
                Wildcard::Alternate => match ingredient.id {
                    5 | 17 | 35 => 3,
                    _ => 0,
                },
            }
        } else {
            u16::try_from(ingredient.damage).unwrap()
        };
        cells[slot] = Some(Stack {
            id: ingredient.id,
            count: match counts {
                Counts::Native => ingredient.count,
                Counts::One => 1,
            },
            damage,
        });
    };
    if recipe.shapeless {
        for (slot, ingredient) in recipe.ingredients.iter().flatten().enumerate() {
            fill(*ingredient, slot, &mut cells);
        }
    } else {
        for row in 0..recipe.height {
            for column in 0..recipe.width {
                if let Some(ingredient) = recipe.ingredients[row * recipe.width + column] {
                    fill(ingredient, row * width + column, &mut cells);
                }
            }
        }
    }
    (width, height, cells)
}

#[derive(Clone, Copy)]
enum Counts {
    Native,
    One,
}

#[derive(Clone, Copy)]
enum Wildcard {
    Zero,
    Alternate,
}

fn cases_for(recipe: &NativeRecipe) -> Vec<Case> {
    let mut cases = Vec::new();
    let (width, height, positive) = materialize(recipe, Counts::Native, Wildcard::Zero);
    cases.push(Case {
        index: recipe.index,
        variant: "positive",
        width,
        height,
        cells: positive.clone(),
    });
    let (_, _, ones) = materialize(recipe, Counts::One, Wildcard::Zero);
    cases.push(Case {
        index: recipe.index,
        variant: "count_one",
        width,
        height,
        cells: ones,
    });
    if recipe
        .ingredients
        .iter()
        .flatten()
        .any(|ingredient| ingredient.damage == -1)
    {
        let (_, _, alternate) = materialize(recipe, Counts::Native, Wildcard::Alternate);
        cases.push(Case {
            index: recipe.index,
            variant: "wildcard_alt",
            width,
            height,
            cells: alternate,
        });
    }
    if let Some(empty) = positive.iter().position(Option::is_none) {
        let mut cells = positive.clone();
        cells[empty] = Some(Stack {
            id: 1,
            count: 1,
            damage: 0,
        });
        cases.push(Case {
            index: recipe.index,
            variant: "extra_item",
            width,
            height,
            cells,
        });
    }
    if let Some((flat, Some(_))) = recipe.ingredients.iter().enumerate().find(|(_, cell)| {
        cell.as_ref()
            .is_some_and(|ingredient| ingredient.damage >= 0)
    }) {
        let slot = if recipe.shapeless {
            flat
        } else {
            (flat / recipe.width) * width + flat % recipe.width
        };
        let exact = positive[slot].unwrap();
        let mut cells = positive.clone();
        cells[slot] = Some(Stack {
            damage: if exact.damage == 15 {
                14
            } else {
                exact.damage + 1
            },
            ..exact
        });
        cases.push(Case {
            index: recipe.index,
            variant: "wrong_metadata",
            width,
            height,
            cells,
        });
    }
    // A shaped pattern can be broken by displacing one occupied cell into a
    // free neighbour; shapeless recipes are order-independent, so no such
    // nearest-neighbour near-miss exists for them.
    if !recipe.shapeless
        && let Some(occupied) = positive.iter().position(Option::is_some)
    {
        let row = occupied / width;
        let column = occupied % width;
        let target = if column + 1 < width && positive[occupied + 1].is_none() {
            Some(occupied + 1)
        } else if row + 1 < height && positive[occupied + width].is_none() {
            Some(occupied + width)
        } else {
            None
        };
        if let Some(target) = target {
            let mut cells = positive.clone();
            cells[target] = cells[occupied];
            cells[occupied] = None;
            cases.push(Case {
                index: recipe.index,
                variant: "wrong_position",
                width,
                height,
                cells,
            });
        }
    }
    cases
}

fn encode_cells(cells: &[Option<Stack>]) -> String {
    cells
        .iter()
        .map(|cell| match cell {
            Some(stack) => format!("{}:{}:{}", stack.id, stack.count, stack.damage),
            None => "-".to_owned(),
        })
        .collect::<Vec<_>>()
        .join(",")
}

fn execute(input: &[u8], stdout: &mut impl Write) -> Result<(), String> {
    let recipes = parse_native(input)?;
    let mut cases = Vec::new();
    for recipe in &recipes {
        cases.extend(cases_for(recipe));
    }
    let mut staged = format!(
        "{PROBE_HEADER}\t1\t{NATIVE_TSV_SHA256}\t{}\n{ROW_HEADER}\n",
        cases.len()
    );
    for case in &cases {
        let result = result_in(case.width, case.height, &case.cells);
        let (result_id, result_count, result_damage) = match result {
            Some(stack) => (
                stack.id.to_string(),
                stack.count.to_string(),
                stack.damage.to_string(),
            ),
            None => ("-".to_owned(), "-".to_owned(), "-".to_owned()),
        };
        staged.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            case.index,
            case.variant,
            case.width,
            case.height,
            encode_cells(&case.cells),
            result_id,
            result_count,
            result_damage
        ));
    }
    stdout
        .write_all(staged.as_bytes())
        .map_err(|error| format!("write stdout: {error}"))
}

fn run() -> Result<(), String> {
    let mut input = Vec::new();
    io::stdin()
        .take((MAX_INPUT_BYTES + 1) as u64)
        .read_to_end(&mut input)
        .map_err(|error| format!("read stdin: {error}"))?;
    if input.len() > MAX_INPUT_BYTES {
        return Err("input exceeds byte limit".to_owned());
    }
    execute(&input, &mut io::stdout().lock())
}

fn main() {
    if let Err(error) = run() {
        let _ = writeln!(io::stderr().lock(), "crafting_registry_probe: {error}");
        std::process::exit(2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NATIVE: &str = include_str!("../../../tests/fixtures/crafting_registry/native.tsv");

    fn output() -> String {
        let mut result = Vec::new();
        execute(NATIVE.as_bytes(), &mut result).unwrap();
        String::from_utf8(result).unwrap()
    }

    #[test]
    fn frozen_native_fixture_parses_and_covers_all_151_recipes() {
        let recipes = parse_native(NATIVE.as_bytes()).unwrap();
        assert_eq!(recipes.len(), RECIPE_COUNT);
        for (position, recipe) in recipes.iter().enumerate() {
            assert_eq!(usize::from(recipe.index), position);
        }
    }

    #[test]
    fn every_recipe_has_a_positive_case_and_all_variants_are_self_describing() {
        let text = output();
        let lines: Vec<_> = text.lines().collect();
        assert_eq!(lines[0].split('\t').nth(2), Some(NATIVE_TSV_SHA256));
        assert_eq!(lines[1], ROW_HEADER);
        let rows = &lines[2..];
        assert_eq!(
            rows.len(),
            text.lines()
                .nth(0)
                .unwrap()
                .split('\t')
                .nth(3)
                .unwrap()
                .parse::<usize>()
                .unwrap()
        );
        for recipe in parse_native(NATIVE.as_bytes()).unwrap() {
            assert!(
                rows.iter()
                    .any(|row| row.starts_with(&format!("{}\tpositive\t", recipe.index))),
                "missing positive case {}",
                recipe.index
            );
        }
        for variant in ["extra_item", "wrong_metadata", "wrong_position"] {
            assert!(
                rows.iter()
                    .any(|row| row.split('\t').nth(1) == Some(variant)),
                "missing {variant}"
            );
        }
        for row in rows {
            let fields: Vec<_> = row.split('\t').collect();
            assert_eq!(fields.len(), 8, "{row}");
            let width: usize = fields[2].parse().unwrap();
            let height: usize = fields[3].parse().unwrap();
            assert_eq!(fields[4].split(',').count(), width * height, "{row}");
        }
    }

    #[test]
    fn positive_results_match_the_registered_outputs_exactly() {
        let recipes = parse_native(NATIVE.as_bytes()).unwrap();
        let text = output();
        for row in text
            .lines()
            .skip(2)
            .filter(|row| row.split('\t').nth(1) == Some("positive"))
        {
            let fields: Vec<_> = row.split('\t').collect();
            let expected = recipes[fields[0].parse::<usize>().unwrap()].result;
            assert_eq!(
                fields[5..].join(":"),
                format!("{}:{}:{}", expected.0, expected.1, expected.2),
                "{row}"
            );
        }
    }

    #[test]
    fn malformed_inputs_are_rejected_atomically() {
        let bad_inputs: Vec<Vec<u8>> = vec![
            Vec::new(),
            NATIVE.replace(JAR_SHA, "wrong").into_bytes(),
            format!("{NATIVE}extra line\n").into_bytes(),
            NATIVE.replace('\n', "\r\n").into_bytes(),
            NATIVE.replace("17:1:-1", "17:1:-2").into_bytes(),
            NATIVE.replace("17:1:-1", "17:1:x").into_bytes(),
            NATIVE.replace("#case index", "#wrong index").into_bytes(),
            NATIVE
                .replace("#class_sha256 hk", "#class_sha256 zz")
                .into_bytes(),
            format!("{NATIVE}x").into_bytes(),
            vec![b'x'; MAX_INPUT_BYTES + 1],
        ];
        for input in bad_inputs {
            let mut staged = Vec::new();
            assert!(
                execute(&input, &mut staged).is_err(),
                "accepted malformed input"
            );
            assert!(staged.is_empty(), "partial stdout for malformed input");
        }
    }

    #[test]
    fn deterministic_output_is_stable_across_runs() {
        assert_eq!(output(), output());
        let mut by_index = std::collections::BTreeMap::new();
        for row in output().lines().skip(2) {
            let index: u16 = row.split('\t').next().unwrap().parse().unwrap();
            *by_index.entry(index).or_insert(0) += 1;
        }
        assert_eq!(by_index.len(), RECIPE_COUNT);
    }
}
