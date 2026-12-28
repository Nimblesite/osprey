reduce (.[] | .customer.address.city as $city | .items[] | {$city, amount: (.price * .quantity)}) as $line ([];
  if any(.[]; .city == $line.city) then map(if .city == $line.city then .amount += $line.amount | .rows += 1 else . end)
  else . + [$line + {rows: 1}] end)
