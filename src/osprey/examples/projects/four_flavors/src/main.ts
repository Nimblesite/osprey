// osprey: namespace=shop
import { price } from "./pricing";

/** A zero divisor answers zero, so a price never fails. */
console.log(`price=${unwrapOr(attempt(() => price(7)), 0)}`);
