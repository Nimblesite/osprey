# The same report as `program`, written for jq.
[.[] | . as $order | .items[] | select($order.status == "paid" and .price * .quantity > 20)
 | {order: $order.id, customer: $order.customer.name, sku, net: (.price * .quantity | . - . / 10), coupon: ($order.coupon // "none")}]
| sort_by(-.net)
