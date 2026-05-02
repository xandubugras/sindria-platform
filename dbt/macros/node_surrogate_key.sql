{% macro node_surrogate_key(fields) %}
    lower(concat_ws('-', {% for field in fields %}{{ field }}{% if not loop.last %}, '-', {% endif %}{% endfor %}))
{% endmacro %}
